use std::fmt;

#[derive(Debug)]
pub enum CoreError {
    Http(reqwest::Error),
    Status { status: u16, body: String },
    /// YouTube answered, and the answer is no: an age gate, a region block, a takedown.
    Unplayable(String),
    Json(serde_json::Error),
    Io(std::io::Error),
}

impl CoreError {
    /// Google wants no more requests from here for a while. It has a page for that, "Sorry...".
    pub fn refused(&self) -> bool {
        matches!(self, Self::Status { status: 429, .. }) || matches!(self, Self::Status { status: 403, body } if body.contains("<title>Sorry"))
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::Http(e) => write!(f, "http error: {e}"),
            e if e.refused() => write!(f, "http status 429"),
            CoreError::Status { status, body } => {
                write!(f, "http status {status}: {}", body.chars().take(300).collect::<String>())
            }
            CoreError::Unplayable(why) => write!(f, "unplayable: {why}"),
            CoreError::Json(e) => write!(f, "json error: {e}"),
            CoreError::Io(e) => write!(f, "io error: {e}"),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<reqwest::Error> for CoreError {
    fn from(e: reqwest::Error) -> Self {
        CoreError::Http(e)
    }
}

impl From<serde_json::Error> for CoreError {
    fn from(e: serde_json::Error) -> Self {
        CoreError::Json(e)
    }
}

impl From<std::io::Error> for CoreError {
    fn from(e: std::io::Error) -> Self {
        CoreError::Io(e)
    }
}
