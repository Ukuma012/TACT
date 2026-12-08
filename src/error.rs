use std::fmt;

#[derive(Debug)]
pub enum TACTError {
    Io(std::io::Error),
    Parse { field: String },
    Mapf(mapf_rs::base::Error),
}

impl fmt::Display for TACTError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TACTError::Io(e) => write!(f, "IO Error: {e}"),
            TACTError::Parse { field } => write!(f, "Parse error: failed to parse {field}"),
            TACTError::Mapf(e) => write!(f, "MAPF error: {e}"),
        }
    }
}

impl std::error::Error for TACTError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            TACTError::Io(e) => Some(e),
            TACTError::Parse { .. } => None,
            TACTError::Mapf(e) => Some(e),
        }
    }
}

impl From<std::io::Error> for TACTError {
    fn from(e: std::io::Error) -> Self {
        TACTError::Io(e)
    }
}

impl From<mapf_rs::base::Error> for TACTError {
    fn from(e: mapf_rs::base::Error) -> Self {
        TACTError::Mapf(e)
    }
}

pub type Result<T> = std::result::Result<T, TACTError>;
