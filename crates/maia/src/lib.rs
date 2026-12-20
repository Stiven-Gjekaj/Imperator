//! Runs the Maia-3 network and gives a probability for each legal move.

mod encode;
mod network;
mod predictor;
mod widen;

pub use network::{Network, Provider, Request};
pub use predictor::{Maia, Prediction, Value, with_temperature};

#[derive(Debug, thiserror::Error)]
pub enum MaiaError {
    #[error("there is no Maia-3 model in {0}. Run scripts/fetch_models.py")]
    NoModel(std::path::PathBuf),
    #[error("ONNX Runtime failed: {0}")]
    Runtime(#[from] ort::Error),
    #[error("the model does not have the expected inputs or outputs")]
    Shape,
}
