use thiserror::Error;

#[derive(Debug, Error)]
pub enum CliCleanError {
    #[error("Atuin is not installed or not found in PATH")]
    AtuinNotFound,

    #[error("Homebrew is not installed or not found in PATH")]
    HomebrewNotFound,

    #[error("Failed to execute command: {0}")]
    CommandExecutionFailed(String),

    #[error("Failed to parse configuration: {0}")]
    ConfigParseError(String),

    #[error("Cannot determine config file path: HOME environment variable is not set")]
    ConfigPathNotFound,

    #[error("Failed to parse Homebrew JSON: {0}")]
    BrewJsonParseError(String),

    #[error("Failed to parse Atuin output: {0}")]
    AtuinParseError(String),

    #[error("Failed to build glob pattern: {0}")]
    GlobPatternError(String),

    #[error("IO error")]
    IoError(#[from] std::io::Error),

    #[error("User cancelled operation")]
    UserCancelled,
}

pub type Result<T> = std::result::Result<T, rootcause::Report<CliCleanError>>;
