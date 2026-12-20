//! The ONNX Runtime session.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

use ort::environment::Environment;
use ort::session::builder::{AutoDevicePolicy, GraphOptimizationLevel};
use ort::session::{Session, SessionInputValue};
use ort::value::Tensor;
use shakmaty::Chess;

use crate::MaiaError;
use crate::encode::{self, CHANNELS, HISTORY, MOVES, SQUARES};
use crate::widen::{Buffer, widen};

/// The hardware that runs the network.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Provider {
    /// TensorRT, then CUDA, then the CPU. A build has only the providers of
    /// its Cargo features.
    #[default]
    Auto,
    Cpu,
    /// CoreML is slower than the CPU for this network on an Apple M5, so
    /// `Auto` does not use it.
    CoreMl,
}

/// A game up to now, and the ratings of the side to move and its opponent.
pub struct Request<'a> {
    pub positions: &'a [Chess],
    pub elo_self: f32,
    pub elo_oppo: f32,
}

/// The raw output of the network for one position.
pub struct Output {
    pub moves: Vec<f32>,
    /// The logits of a loss, a draw, and a win.
    pub value: [f32; 3],
}

pub struct Network {
    session: Session,
    sees_history: bool,
}

/// ONNX Runtime permits one environment for each process.
fn environment() -> Result<&'static Environment, MaiaError> {
    static ENVIRONMENT: OnceLock<Environment> = OnceLock::new();
    if let Some(environment) = ENVIRONMENT.get() {
        return Ok(environment);
    }
    let environment = ort::init().with_name("imperator").build()?;
    Ok(ENVIRONMENT.get_or_init(|| environment))
}

/// A graphics card runs fp16, and a CPU runs fp32.
const GPU: bool = cfg!(any(feature = "cuda", feature = "tensorrt"));

/// The best model in a folder for the hardware of this build.
///
/// A model that sees the history is the first choice, because it agrees with
/// the training of Maia-3. A larger model is better than a smaller one. A CPU
/// runs fp32 faster than fp16. `scripts/make_fp32.py` makes the fp32 model
/// that sees the history.
pub fn find(folder: &Path) -> Result<PathBuf, MaiaError> {
    let kinds = if GPU {
        ["fp16.history", "fp32.history", "fp16", "fp32"]
    } else {
        ["fp32.history", "fp16.history", "fp32", "fp16"]
    };
    ["79m", "23m", "5m"]
        .iter()
        .flat_map(|size| kinds.map(|kind| folder.join(format!("maia3-{size}.{kind}.onnx"))))
        .find(|path| path.is_file())
        .ok_or_else(|| MaiaError::NoModel(folder.into()))
}

impl Network {
    pub fn load(path: &Path, provider: Provider) -> Result<Network, MaiaError> {
        let start = Instant::now();
        // ONNX Runtime has a fault in the stronger optimizations of fp16.
        // The default policy of `ort` adds CoreML on macOS without a request.
        // CoreML makes the network 2.7 times slower on an Apple M5.
        let mut builder = Session::builder(environment()?)?
            .with_auto_device(AutoDevicePolicy::PreferCPU)
            .map_err(ort::Error::from)?
            .with_optimization_level(GraphOptimizationLevel::Level1)
            .map_err(ort::Error::from)?
            .with_execution_providers(providers(provider))
            .map_err(ort::Error::from)?;
        let cpu = provider == Provider::Cpu || provider == Provider::Auto && !GPU;
        let half = cpu && path.to_string_lossy().contains(".fp16");
        let wide = half.then(|| widen(&Buffer::read(path)?)).flatten();
        let session = match &wide {
            Some(model) => builder.commit_from_memory(model)?,
            None => builder.commit_from_file(path)?,
        };
        drop(wide);
        let has = |name: &str| session.inputs().iter().any(|input| input.name() == name);
        if !(has("tokens") && has("elo_self") && has("elo_oppo")) {
            return Err(MaiaError::Shape);
        }
        let mut network = Network {
            sees_history: has("history"),
            session,
        };
        // The first run is slow, so it is not part of a move.
        network.run(&[Request {
            positions: &[Chess::default()],
            elo_self: 1500.0,
            elo_oppo: 1500.0,
        }])?;
        tracing::info!(
            model = %path.display(),
            history = network.sees_history,
            time = ?start.elapsed(),
            "Maia-3 is ready"
        );
        Ok(network)
    }

    pub fn sees_history(&self) -> bool {
        self.sees_history
    }

    /// Runs the network on some games at the same time. It looks at the last
    /// position of each one.
    pub fn run(&mut self, games: &[Request<'_>]) -> Result<Vec<Output>, MaiaError> {
        let count = games.len();
        let mut tokens = Vec::with_capacity(count * SQUARES * CHANNELS);
        let mut history = Vec::new();
        for game in games {
            let position = game.positions.last().ok_or(MaiaError::Shape)?;
            tokens.extend(encode::tokens(position));
            if self.sees_history {
                history.extend(encode::history(game.positions));
            }
        }
        let own: Vec<f32> = games.iter().map(|game| game.elo_self).collect();
        let other: Vec<f32> = games.iter().map(|game| game.elo_oppo).collect();
        let tokens = Tensor::from_array(([count, SQUARES, CHANNELS], tokens))?;
        let mut inputs: Vec<(&str, SessionInputValue)> = vec![
            ("tokens", tokens.into()),
            ("elo_self", Tensor::from_array(([count], own))?.into()),
            ("elo_oppo", Tensor::from_array(([count], other))?.into()),
        ];
        if self.sees_history {
            let shape = [count, SQUARES, HISTORY * CHANNELS];
            inputs.push(("history", Tensor::from_array((shape, history))?.into()));
        }
        let outputs = self.session.run(inputs)?;
        let moves = outputs.get("logits_move").ok_or(MaiaError::Shape)?;
        let value = outputs.get("logits_value").ok_or(MaiaError::Shape)?;
        let (_, moves) = moves.try_extract_tensor::<f32>()?;
        let (_, value) = value.try_extract_tensor::<f32>()?;
        if moves.len() != count * MOVES || value.len() != count * 3 {
            return Err(MaiaError::Shape);
        }
        let outputs = moves.chunks(MOVES).zip(value.chunks(3));
        Ok(outputs
            .map(|(moves, value)| Output {
                moves: moves.to_vec(),
                value: [value[0], value[1], value[2]],
            })
            .collect())
    }
}

/// ONNX Runtime uses the CPU if no provider in the list starts.
fn providers(provider: Provider) -> Vec<ort::ep::ExecutionProviderDispatch> {
    match provider {
        Provider::Cpu => Vec::new(),
        Provider::Auto => vec![
            #[cfg(feature = "tensorrt")]
            ort::ep::TensorRT::default().build(),
            #[cfg(feature = "cuda")]
            ort::ep::CUDA::default().build(),
        ],
        Provider::CoreMl => vec![
            #[cfg(feature = "coreml")]
            ort::ep::CoreML::default()
                .with_model_format(ort::ep::coreml::ModelFormat::MLProgram)
                .build(),
        ],
    }
}
