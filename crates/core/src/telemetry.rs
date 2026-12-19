//! The setup of `tracing` for the programs.

use std::io;

use tracing::Subscriber;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::{MakeWriter, format::FmtSpan};

/// The environment variable that changes the level of the log. It takes the
/// directives of `EnvFilter`, for example `debug` or `imperator_maia=trace`.
pub const VARIABLE: &str = "IMPERATOR_LOG";
/// ONNX Runtime writes lines that the user cannot use.
const DEFAULT: &str = "info,ort=error";

/// Sends the log of this program to the standard error.
///
/// The UCI protocol uses the standard output, so no log line can go there.
///
/// # Panics
///
/// A program can call this function only one time.
pub fn init() {
    let directives = std::env::var(VARIABLE).ok();
    let (filter, problem) = filter(directives.as_deref());
    tracing::subscriber::set_global_default(subscriber(filter, io::stderr))
        .expect("the program calls init one time");
    if let Some(problem) = problem {
        tracing::warn!("{problem}");
    }
}

/// Reads the directives. Directives that are not valid give the default
/// level and a message for the log.
fn filter(directives: Option<&str>) -> (EnvFilter, Option<String>) {
    let default = || EnvFilter::new(DEFAULT);
    let Some(directives) = directives else {
        return (default(), None);
    };
    match EnvFilter::try_new(directives) {
        Ok(filter) => (filter, None),
        Err(error) => (
            default(),
            Some(format!(
                "{VARIABLE} is not valid, so the level is info: {error}"
            )),
        ),
    }
}

/// Each span writes one line with its time when it closes.
fn subscriber<W>(filter: EnvFilter, writer: W) -> impl Subscriber + Send + Sync
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_span_events(FmtSpan::CLOSE)
        .with_ansi(false)
        .with_writer(writer)
        .finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Buffer(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Buffer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// The log that some code writes with the given directives.
    fn log(directives: Option<&str>, code: impl FnOnce()) -> String {
        let buffer = Buffer::default();
        let writer = buffer.clone();
        let (filter, _) = filter(directives);
        tracing::subscriber::with_default(subscriber(filter, move || writer.clone()), code);
        let bytes = buffer.0.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap()
    }

    fn two_levels() {
        tracing::info!("an info line");
        tracing::debug!("a debug line");
    }

    #[test]
    fn the_default_level_is_info() {
        let log = log(None, two_levels);
        assert!(log.contains("an info line"), "{log}");
        assert!(!log.contains("a debug line"), "{log}");
    }

    #[test]
    fn the_directives_change_the_level() {
        let log = log(Some("debug"), two_levels);
        assert!(log.contains("a debug line"), "{log}");
    }

    #[test]
    fn directives_that_are_not_valid_give_the_default_level_and_a_message() {
        let directives = Some("imperator=notalevel");
        let log = log(directives, two_levels);
        assert!(log.contains("an info line"), "{log}");
        assert!(!log.contains("a debug line"), "{log}");
        let (_, problem) = filter(directives);
        assert!(problem.unwrap().contains(VARIABLE));
    }

    #[test]
    fn a_span_writes_its_time_when_it_closes() {
        let log = log(None, || drop(tracing::info_span!("a_stage").entered()));
        assert!(log.contains("a_stage"), "{log}");
        assert!(log.contains("time.busy"), "{log}");
    }
}
