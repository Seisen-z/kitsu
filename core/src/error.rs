use std::fmt;

/// What went wrong, in terms a screen can act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ErrorKind {
    Network,
    RateLimited,
    NotFound,
    Storage,
    /// The input is not something the core can use, such as a bad link.
    Invalid,
}

/// The one error type the core returns to the UIs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CoreError {
    pub kind: ErrorKind,
    pub message: String,
}

impl CoreError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for CoreError {}

pub type Result<T> = std::result::Result<T, CoreError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_the_message_only() {
        let e = CoreError::new(ErrorKind::NotFound, "No such anime");
        assert_eq!(e.to_string(), "No such anime");
        assert_eq!(e.kind, ErrorKind::NotFound);
    }
}
