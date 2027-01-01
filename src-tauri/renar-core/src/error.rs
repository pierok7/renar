use std::fmt;

/// Unified error type for Renar backend operations.
/// Serializes cleanly as a user-friendly string across the Tauri IPC boundary.
#[derive(Debug)]
pub enum MoneyError {
    Crypto(String),
    Database(String),
    Io(String),
    Validation(String),
    VaultLocked,
    NotFound(String),
}

impl fmt::Display for MoneyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MoneyError::Crypto(msg) => write!(f, "Errore crittografico: {msg}"),
            MoneyError::Database(msg) => write!(f, "Errore database: {msg}"),
            MoneyError::Io(msg) => write!(f, "Errore I/O: {msg}"),
            MoneyError::Validation(msg) => write!(f, "Validazione fallita: {msg}"),
            MoneyError::VaultLocked => {
                write!(f, "Vault bloccato: sbloccare il vault prima di procedere")
            }
            MoneyError::NotFound(msg) => write!(f, "Elemento non trovato: {msg}"),
        }
    }
}

impl std::error::Error for MoneyError {}

impl serde::Serialize for MoneyError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

impl From<std::io::Error> for MoneyError {
    fn from(err: std::io::Error) -> Self {
        MoneyError::Io(err.to_string())
    }
}

impl From<rusqlite::Error> for MoneyError {
    fn from(err: rusqlite::Error) -> Self {
        MoneyError::Database(err.to_string())
    }
}

pub type MoneyResult<T> = Result<T, MoneyError>;
