/// Optional integration with the macOS `shortcuts` CLI tool (macOS 12+).
///
/// The `shortcuts` binary lets us run named Shortcuts from the command line.
/// Users can create a Shortcut in the Shortcuts app that enables/disables a
/// specific Focus mode and then reference it by name through this module.
///
/// This is provided as a *supplemental* mechanism; the direct database
/// approach in `database.rs` is preferred because it doesn't require any
/// user-created shortcuts.
use crate::error::{FocusError, FocusResult};
use std::process::Command;

/// Check whether the `shortcuts` CLI tool is available on `$PATH`.
pub fn is_available() -> bool {
    Command::new("shortcuts")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Run a Shortcut by name.
///
/// ```no_run
/// use macos_focus::macos::shortcuts;
/// shortcuts::run("Turn On Do Not Disturb").unwrap();
/// ```
pub fn run(shortcut_name: &str) -> FocusResult<()> {
    let output = Command::new("shortcuts")
        .args(["run", shortcut_name])
        .output()
        .map_err(|e| FocusError::SubprocessSpawnError {
            command: "shortcuts".into(),
            source: e,
        })?;

    if output.status.success() {
        Ok(())
    } else {
        Err(FocusError::SubprocessFailed {
            command: format!("shortcuts run {:?}", shortcut_name),
            code: output.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

/// List the names of all Shortcuts currently installed for this user.
///
/// Returns an empty `Vec` when the `shortcuts` tool is unavailable.
pub fn list() -> FocusResult<Vec<String>> {
    if !is_available() {
        return Ok(vec![]);
    }

    let output = Command::new("shortcuts")
        .arg("list")
        .output()
        .map_err(|e| FocusError::SubprocessSpawnError {
            command: "shortcuts".into(),
            source: e,
        })?;

    if !output.status.success() {
        return Err(FocusError::SubprocessFailed {
            command: "shortcuts list".into(),
            code: output.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    let names = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();

    Ok(names)
}
