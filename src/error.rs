//! Error types for the `macos-focus` crate.
//!
//! All fallible operations return [`FocusResult<T>`], which is an alias for
//! `Result<T, FocusError>`.  Match on [`FocusError`] variants to handle
//! specific failure modes:
//!
//! ```no_run
//! use macos_focus::{FocusError, FocusManager, FocusMode};
//!
//! let mgr = FocusManager::new().unwrap();
//! match mgr.enable(FocusMode::DoNotDisturb) {
//!     Ok(())                                    => println!("enabled"),
//!     Err(FocusError::UnsupportedPlatform)      => eprintln!("macOS only"),
//!     Err(FocusError::DatabaseIo { path, .. })  => eprintln!("I/O error: {path:?}"),
//!     Err(FocusError::DatabaseParse { .. })     => eprintln!("unexpected JSON schema"),
//!     Err(e)                                    => eprintln!("error: {e}"),
//! }
//! ```

use std::path::PathBuf;

/// All errors that can occur when reading or writing macOS Focus Mode state.
#[derive(Debug, thiserror::Error)]
pub enum FocusError {
    /// Returned on every call when the library is compiled for a non-macOS
    /// target.  All public methods check this at runtime so that code using
    /// `macos-focus` compiles cross-platform even though it can only run on
    /// macOS.
    #[error("unsupported platform: macOS is required")]
    UnsupportedPlatform,

    /// The detected macOS version is too old to support the requested
    /// operation.  Currently unused internally but available for callers that
    /// wish to gate behaviour by version.
    #[error("macOS {required} or later is required (detected: {detected})")]
    UnsupportedVersion {
        /// The minimum version string required (e.g. `"12.0"`).
        required: String,
        /// The version string that was actually detected.
        detected: String,
    },

    /// A helper subprocess (`sw_vers`, `shortcuts`, `defaults`, `killall`, …)
    /// exited with a non-zero status code.
    #[error("subprocess '{command}' failed with exit code {code}: {stderr}")]
    SubprocessFailed {
        /// The command + arguments that were run.
        command: String,
        /// The process exit code.
        code: i32,
        /// Captured standard error output.
        stderr: String,
    },

    /// A helper subprocess could not be spawned at all (binary not found,
    /// permission denied, etc.).
    #[error("failed to spawn subprocess '{command}': {source}")]
    SubprocessSpawnError {
        /// The program name that was attempted.
        command: String,
        /// The underlying OS error.
        #[source]
        source: std::io::Error,
    },

    /// `Assertions.json` or `ModeConfigurations.json` could not be read from
    /// or written to disk.
    #[error("database I/O error at {path}: {source}")]
    DatabaseIo {
        /// Path of the file that caused the error.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },

    /// A Focus database file was read successfully but its JSON did not match
    /// the expected schema.
    ///
    /// This can happen when Apple changes the file format in a new macOS
    /// release.  Please open an issue with the contents of the relevant
    /// `~/Library/DoNotDisturb/DB/` file.
    #[error("failed to parse database at {path}: {source}")]
    DatabaseParse {
        /// Path of the file that could not be parsed.
        path: PathBuf,
        /// The serde_json error describing what went wrong.
        #[source]
        source: serde_json::Error,
    },

    /// `$HOME` is not set in the environment, so the path to
    /// `~/Library/DoNotDisturb/DB/` cannot be constructed.
    #[error("could not determine home directory ($HOME is not set)")]
    HomeDirNotFound,

    /// A [`FocusMode::Custom`][crate::FocusMode::Custom] identifier was
    /// requested but is not present in `ModeConfigurations.json`.
    ///
    /// Use [`FocusManager::available_modes`][crate::FocusManager::available_modes]
    /// to list the modes that are actually configured on this Mac.
    #[error("focus mode '{mode}' is not configured on this system")]
    ModeNotFound {
        /// The `modeIdentifier` that was not found.
        mode: String,
    },

    /// A Darwin `notify_post(3)` call failed.
    ///
    /// This is non-fatal in normal usage — the crate ignores this error when
    /// posting notifications after a write.  It is exposed here so callers
    /// that call the notification helpers directly can handle it.
    #[error("failed to post Darwin notification '{name}': error code {code}")]
    NotificationPostFailed {
        /// The notification name that was posted.
        name: String,
        /// The status code returned by `notify_post`.
        code: u32,
    },

    /// A generic I/O error not associated with a specific database file.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Convenience `Result` alias used throughout this crate.
///
/// ```no_run
/// fn do_something() -> macos_focus::FocusResult<()> {
///     let mgr = macos_focus::FocusManager::new()?;
///     mgr.enable_do_not_disturb()?;
///     Ok(())
/// }
/// ```
pub type FocusResult<T> = std::result::Result<T, FocusError>;
