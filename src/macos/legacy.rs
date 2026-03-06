/// Legacy Do Not Disturb control for macOS 10.x – 11.x (Big Sur and earlier).
///
/// On older systems, DND is stored in the per-host notification center prefs:
///
///   `defaults -currentHost read com.apple.notificationcenterui doNotDisturb`
///
/// Toggling DND also requires restarting NotificationCenter.
use crate::error::{FocusError, FocusResult};
use crate::mode::{FocusMode, FocusStatus, StatusSource};
use std::process::Command;

const DOMAIN: &str = "com.apple.notificationcenterui";
const KEY: &str = "doNotDisturb";

/// Query legacy DND state via `defaults -currentHost read`.
pub fn read_status() -> FocusResult<FocusStatus> {
    let output = Command::new("defaults")
        .args(["-currentHost", "read", DOMAIN, KEY])
        .output()
        .map_err(|e| FocusError::SubprocessSpawnError {
            command: "defaults".into(),
            source: e,
        })?;

    // A value of "1" means DND is on; "0" or a read failure means off.
    let stdout = String::from_utf8_lossy(&output.stdout);
    let active = stdout.trim() == "1";

    if active {
        Ok(FocusStatus::active(FocusMode::DoNotDisturb, StatusSource::LegacyDefaults))
    } else {
        Ok(FocusStatus::inactive(StatusSource::LegacyDefaults))
    }
}

/// Enable legacy Do Not Disturb.
pub fn enable() -> FocusResult<()> {
    defaults_write("1")?;
    restart_notification_center()
}

/// Disable legacy Do Not Disturb.
pub fn disable() -> FocusResult<()> {
    defaults_write("0")?;
    restart_notification_center()
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn defaults_write(value: &str) -> FocusResult<()> {
    // Write the boolean flag.
    run_cmd(
        "defaults",
        &["-currentHost", "write", DOMAIN, KEY, "-boolean", value],
    )?;

    // Also update the date key so Notification Center knows when DND was set.
    let date = chrono_or_fallback();
    run_cmd(
        "defaults",
        &["-currentHost", "write", DOMAIN, "doNotDisturbDate", "-date", &date],
    )
}

fn restart_notification_center() -> FocusResult<()> {
    // `killall` returns non-zero if the process is not running — that's fine.
    let _ = Command::new("killall")
        .arg("NotificationCenter")
        .output();
    Ok(())
}

fn run_cmd(program: &str, args: &[&str]) -> FocusResult<()> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| FocusError::SubprocessSpawnError {
            command: program.into(),
            source: e,
        })?;

    if output.status.success() {
        Ok(())
    } else {
        Err(FocusError::SubprocessFailed {
            command: format!("{} {}", program, args.join(" ")),
            code: output.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

/// Return a UTC date string in the format `defaults` expects:
///   `"YYYY-MM-DD HH:MM:SS +0000"`
///
/// We use the system `date` command as a zero-dependency fallback.
fn chrono_or_fallback() -> String {
    // Try the `date` command.
    if let Ok(out) = Command::new("date")
        .args(["-u", "+%Y-%m-%d %H:%M:%S +0000"])
        .output()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if !s.is_empty() {
            return s;
        }
    }
    // Absolute fallback: just use a static valid-ish date string.
    "2001-01-01 00:00:00 +0000".to_owned()
}
