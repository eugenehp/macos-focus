//! macOS version detection via `sw_vers`.

use crate::error::{FocusError, FocusResult};
use std::process::Command;

/// A parsed macOS version triple `(major, minor, patch)`.
///
/// Implements [`Ord`] so versions can be compared directly:
///
/// ```
/// use macos_focus::macos::version::MacOsVersion;
///
/// assert!(MacOsVersion::MONTEREY > MacOsVersion::BIG_SUR);
/// assert!(MacOsVersion { major: 15, minor: 0, patch: 0 } > MacOsVersion::MONTEREY);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MacOsVersion {
    /// Major version number (e.g. `15` for Sequoia, `12` for Monterey).
    pub major: u32,
    /// Minor version number.
    pub minor: u32,
    /// Patch version number.
    pub patch: u32,
}

impl MacOsVersion {
    /// macOS 12.0 Monterey — first release with the Focus Mode database.
    pub const MONTEREY: Self = Self { major: 12, minor: 0, patch: 0 };
    /// macOS 11.0 Big Sur.
    pub const BIG_SUR:  Self = Self { major: 11, minor: 0, patch: 0 };
    /// macOS 10.15 Catalina.
    pub const CATALINA: Self = Self { major: 10, minor: 15, patch: 0 };

    /// Returns `true` when running macOS 12 (Monterey) or later.
    ///
    /// On these systems Focus state is stored in
    /// `~/Library/DoNotDisturb/DB/Assertions.json` and controlled via
    /// `donotdisturbd`.  On older systems only the legacy `defaults`
    /// approach is available.
    pub fn is_modern_focus(&self) -> bool {
        *self >= Self::MONTEREY
    }

    /// Detect the running macOS version by executing `sw_vers -productVersion`.
    ///
    /// # Errors
    ///
    /// - [`FocusError::SubprocessSpawnError`] if `sw_vers` cannot be found.
    /// - [`FocusError::SubprocessFailed`] if `sw_vers` exits non-zero.
    pub fn current() -> FocusResult<Self> {
        let output = Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .map_err(|e| FocusError::SubprocessSpawnError {
                command: "sw_vers".into(),
                source: e,
            })?;

        if !output.status.success() {
            return Err(FocusError::SubprocessFailed {
                command: "sw_vers".into(),
                code: output.status.code().unwrap_or(-1),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }

        let s = String::from_utf8_lossy(&output.stdout);
        Self::parse(s.trim())
    }

    /// Parse a dotted version string such as `"12.6.1"` or `"10.15.7"`.
    ///
    /// Missing components default to `0`, so `"14.0"` parses as
    /// `MacOsVersion { major: 14, minor: 0, patch: 0 }`.
    ///
    /// # Errors
    ///
    /// Currently infallible — invalid components are silently replaced with
    /// `0`.  Returns an error type for forward-compatibility.
    pub fn parse(s: &str) -> FocusResult<Self> {
        let parts: Vec<&str> = s.trim().splitn(3, '.').collect();
        let n = |idx: usize| parts.get(idx).and_then(|s| s.parse().ok()).unwrap_or(0u32);
        Ok(Self { major: n(0), minor: n(1), patch: n(2) })
    }
}

impl std::fmt::Display for MacOsVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_three_components() {
        let v = MacOsVersion::parse("12.6.1").unwrap();
        assert_eq!(v, MacOsVersion { major: 12, minor: 6, patch: 1 });
    }

    #[test]
    fn parse_two_components() {
        let v = MacOsVersion::parse("14.0").unwrap();
        assert_eq!(v, MacOsVersion { major: 14, minor: 0, patch: 0 });
    }

    #[test]
    fn parse_leading_trailing_whitespace() {
        let v = MacOsVersion::parse("  15.3.0\n").unwrap();
        assert_eq!(v, MacOsVersion { major: 15, minor: 3, patch: 0 });
    }

    #[test]
    fn ordering() {
        assert!(MacOsVersion::MONTEREY > MacOsVersion::BIG_SUR);
        assert!(MacOsVersion::BIG_SUR  > MacOsVersion::CATALINA);
        assert!(MacOsVersion { major: 26, minor: 3, patch: 0 } > MacOsVersion::MONTEREY);
    }

    #[test]
    fn is_modern_focus() {
        assert!( MacOsVersion { major: 12, minor: 0, patch: 0 }.is_modern_focus());
        assert!( MacOsVersion { major: 15, minor: 3, patch: 0 }.is_modern_focus());
        assert!( MacOsVersion { major: 26, minor: 3, patch: 0 }.is_modern_focus());
        assert!(!MacOsVersion { major: 11, minor: 7, patch: 0 }.is_modern_focus());
        assert!(!MacOsVersion { major: 10, minor: 15, patch: 7 }.is_modern_focus());
    }

    #[test]
    fn display() {
        assert_eq!(MacOsVersion { major: 12, minor: 6, patch: 1 }.to_string(), "12.6.1");
    }
}
