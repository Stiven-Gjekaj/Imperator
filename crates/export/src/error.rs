use std::io;

/// Why an export or the reading of a shared file does not work. The text is a
/// sentence for a person.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("cannot write the file: {0}")]
    Write(#[from] io::Error),
    #[error("the file is damaged: {0}")]
    Json(#[from] serde_json::Error),
    #[error("this file is not {0}")]
    Kind(&'static str),
    #[error("a newer version of Imperator made this file")]
    Newer,
    #[error("{what} is too large: the limit is {limit} KB")]
    Large { what: &'static str, limit: usize },
    #[error("the picture is not a usable SVG file: {0}")]
    Svg(String),
    #[error("the picture is not a usable PNG file: {0}")]
    Png(String),
    #[error("the picture is not a usable JPEG file: {0}")]
    Jpeg(String),
    #[error("the sound is not a usable WAV file: {0}")]
    Sound(&'static str),
    #[error("{0}")]
    Value(String),
    #[error("cannot make the video: {0}")]
    Video(String),
    #[error("the export was stopped")]
    Stopped,
}

impl ExportError {
    /// Checks the number of bytes of a part.
    pub(crate) fn limit(what: &'static str, size: usize, limit: usize) -> Result<(), ExportError> {
        if size > limit {
            let limit = limit / 1024;
            return Err(ExportError::Large { what, limit });
        }
        Ok(())
    }
}
