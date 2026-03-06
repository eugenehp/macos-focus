//! Core types: [`FocusMode`], [`FocusStatus`], [`ModeInfo`], [`StatusSource`].

use serde::{Deserialize, Serialize};
use std::fmt;

// ── FocusMode ─────────────────────────────────────────────────────────────────

/// A macOS Focus / Do Not Disturb mode.
///
/// Each variant corresponds to a first-party Focus mode shipped by Apple.
/// User-created modes are represented by [`FocusMode::Custom`].
///
/// ## `modeIdentifier` strings
///
/// The identifier strings below are the exact values written into
/// `~/Library/DoNotDisturb/DB/Assertions.json` and
/// `~/Library/DoNotDisturb/DB/ModeConfigurations.json`.
/// They were confirmed against a live macOS 15.3 and macOS 26.3 installation.
///
/// Notable quirks:
/// - Do Not Disturb uses `com.apple.donotdisturb.mode.default` (not
///   `com.apple.focus.do-not-disturb` as you might expect).
/// - Driving also lives under the `donotdisturb` namespace.
/// - Sleep uses its own `com.apple.sleep.*` namespace.
/// - macOS 26 custom user modes use `com.apple.donotdisturb.mode.<symbol>`,
///   e.g. `com.apple.donotdisturb.mode.graduationcap.fill`.
///
/// Use [`FocusMode::from_identifier`] to parse a raw identifier string, and
/// [`FocusMode::identifier`] to get the string back from a variant.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", content = "identifier")]
pub enum FocusMode {
    /// Classic "Do Not Disturb" — always available, shown as a moon icon.
    ///
    /// Identifier: `com.apple.donotdisturb.mode.default`
    DoNotDisturb,

    /// "Work" focus (introduced in macOS 12 Monterey).
    ///
    /// Identifier: `com.apple.focus.work`
    Work,

    /// "Personal" focus (introduced in macOS 12 Monterey).
    ///
    /// Identifier: `com.apple.focus.personal`
    Personal,

    /// "Sleep" focus — tied to Bedtime / Wind Down on the device.
    ///
    /// Identifier: `com.apple.sleep.sleep-mode`
    Sleep,

    /// "Driving" focus — can be activated automatically via CarPlay.
    ///
    /// Identifier: `com.apple.donotdisturb.mode.driving`
    Driving,

    /// "Fitness" focus.
    ///
    /// Identifier: `com.apple.focus.fitness`
    Fitness,

    /// "Gaming" focus.
    ///
    /// Identifier: `com.apple.focus.gaming`
    Gaming,

    /// "Mindfulness" focus.
    ///
    /// Identifier: `com.apple.focus.mindfulness`
    Mindfulness,

    /// "Reading" focus.
    ///
    /// Identifier: `com.apple.focus.reading`
    Reading,

    /// A user-created or third-party Focus mode.
    ///
    /// The inner `String` is the full `modeIdentifier` from
    /// `ModeConfigurations.json`, e.g.
    /// `"com.apple.donotdisturb.mode.graduationcap.fill"` for a custom mode
    /// whose icon is a graduation cap.
    ///
    /// Use [`FocusManager::available_modes`][crate::FocusManager::available_modes]
    /// to enumerate the `Custom` modes configured on a given Mac.
    Custom(String),
}

impl FocusMode {
    /// Return the macOS `modeIdentifier` string for this variant.
    ///
    /// This is the exact string written into the Focus database files.
    ///
    /// ```
    /// use macos_focus::FocusMode;
    ///
    /// assert_eq!(FocusMode::DoNotDisturb.identifier(), "com.apple.donotdisturb.mode.default");
    /// assert_eq!(FocusMode::Work.identifier(),         "com.apple.focus.work");
    /// assert_eq!(FocusMode::Sleep.identifier(),        "com.apple.sleep.sleep-mode");
    /// assert_eq!(FocusMode::Custom("com.example.myfocus".into()).identifier(), "com.example.myfocus");
    /// ```
    pub fn identifier(&self) -> &str {
        match self {
            // Pre-Focus-rebranding DND namespace (still used in macOS 26).
            FocusMode::DoNotDisturb => "com.apple.donotdisturb.mode.default",
            FocusMode::Driving      => "com.apple.donotdisturb.mode.driving",

            // Modern Focus namespace (macOS 12+).
            FocusMode::Work         => "com.apple.focus.work",
            FocusMode::Personal     => "com.apple.focus.personal",
            FocusMode::Fitness      => "com.apple.focus.fitness",
            FocusMode::Gaming       => "com.apple.focus.gaming",
            FocusMode::Mindfulness  => "com.apple.focus.mindfulness",
            FocusMode::Reading      => "com.apple.focus.reading",

            // Sleep has its own top-level namespace.
            FocusMode::Sleep        => "com.apple.sleep.sleep-mode",

            FocusMode::Custom(id)   => id.as_str(),
        }
    }

    /// Parse a `modeIdentifier` string into the matching [`FocusMode`] variant.
    ///
    /// Any string that does not match a known first-party identifier is
    /// returned as [`FocusMode::Custom`].
    ///
    /// ```
    /// use macos_focus::FocusMode;
    ///
    /// assert_eq!(FocusMode::from_identifier("com.apple.donotdisturb.mode.default"), FocusMode::DoNotDisturb);
    /// assert_eq!(FocusMode::from_identifier("com.apple.focus.work"),               FocusMode::Work);
    ///
    /// // Unknown identifier → Custom
    /// assert_eq!(
    ///     FocusMode::from_identifier("com.apple.donotdisturb.mode.graduationcap.fill"),
    ///     FocusMode::Custom("com.apple.donotdisturb.mode.graduationcap.fill".into()),
    /// );
    /// ```
    pub fn from_identifier(id: &str) -> Self {
        match id {
            "com.apple.donotdisturb.mode.default"  => FocusMode::DoNotDisturb,
            "com.apple.donotdisturb.mode.driving"  => FocusMode::Driving,
            "com.apple.focus.work"                 => FocusMode::Work,
            "com.apple.focus.personal"             => FocusMode::Personal,
            "com.apple.focus.fitness"              => FocusMode::Fitness,
            "com.apple.focus.gaming"               => FocusMode::Gaming,
            "com.apple.focus.mindfulness"          => FocusMode::Mindfulness,
            "com.apple.focus.reading"              => FocusMode::Reading,
            "com.apple.sleep.sleep-mode"           => FocusMode::Sleep,
            other                                  => FocusMode::Custom(other.to_owned()),
        }
    }

    /// Human-readable display name matching what macOS shows in System Settings.
    ///
    /// For [`FocusMode::Custom`] this returns the raw identifier string
    /// (since the library has no way to look up the user-assigned name without
    /// reading `ModeConfigurations.json` — use
    /// [`FocusManager::available_modes_detailed`][crate::FocusManager::available_modes_detailed]
    /// for that).
    ///
    /// ```
    /// use macos_focus::FocusMode;
    ///
    /// assert_eq!(FocusMode::DoNotDisturb.display_name(), "Do Not Disturb");
    /// assert_eq!(FocusMode::Work.display_name(),         "Work");
    /// ```
    pub fn display_name(&self) -> &str {
        match self {
            FocusMode::DoNotDisturb => "Do Not Disturb",
            FocusMode::Work         => "Work",
            FocusMode::Personal     => "Personal",
            FocusMode::Sleep        => "Sleep",
            FocusMode::Driving      => "Driving",
            FocusMode::Fitness      => "Fitness",
            FocusMode::Gaming       => "Gaming",
            FocusMode::Mindfulness  => "Mindfulness",
            FocusMode::Reading      => "Reading",
            FocusMode::Custom(id)   => id.as_str(),
        }
    }

    /// Returns `true` if this is the classic Do Not Disturb mode.
    ///
    /// ```
    /// use macos_focus::FocusMode;
    ///
    /// assert!(FocusMode::DoNotDisturb.is_do_not_disturb());
    /// assert!(!FocusMode::Work.is_do_not_disturb());
    /// ```
    pub fn is_do_not_disturb(&self) -> bool {
        matches!(self, FocusMode::DoNotDisturb)
    }
}

impl fmt::Display for FocusMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

// ── ModeInfo ──────────────────────────────────────────────────────────────────

/// Detailed metadata for a Focus mode, sourced from
/// `~/Library/DoNotDisturb/DB/ModeConfigurations.json`.
///
/// Obtain a list of these via
/// [`FocusManager::available_modes_detailed`][crate::FocusManager::available_modes_detailed].
///
/// This type is always available (even when compiled for non-macOS targets)
/// so that function signatures using it compile cross-platform.
///
/// Unknown fields from the database are preserved in `extra` so that the
/// file can be round-tripped without data loss even as Apple adds new fields.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModeInfo {
    /// Human-readable display name as shown in System Settings,
    /// e.g. `"Do Not Disturb"` or `"Work"`.
    pub name: String,

    /// Per-device UUID that uniquely identifies this mode *instance*.
    ///
    /// Two Macs with the same DND mode will have different UUIDs here.
    /// This is the `identifier` field inside the `mode` sub-object.
    pub identifier: String,

    /// The bundle-style mode identifier shared across all devices,
    /// e.g. `"com.apple.donotdisturb.mode.default"`.
    ///
    /// This is the key used in `Assertions.json` to refer to the mode.
    #[serde(rename = "modeIdentifier")]
    pub mode_identifier: String,

    /// SF Symbol name for the mode's icon, e.g. `"moon.fill"`.
    ///
    /// Pass this to `Image(systemName:)` in SwiftUI or look it up in
    /// the SF Symbols app.
    #[serde(rename = "symbolImageName")]
    pub symbol_image_name: String,

    /// System color token for the mode's tint, e.g. `"systemIndigoColor"`.
    ///
    /// Strip the `"system"` prefix and `"Color"` suffix to get the
    /// SwiftUI / UIColor name (`"indigo"`, `"teal"`, etc.).
    #[serde(rename = "tintColorName")]
    pub tint_color_name: String,

    /// Apple's internal numeric semantic type.
    ///
    /// Known values (may change across OS versions):
    /// `0` = Do Not Disturb, `1` = Sleep, `2` = Driving, `4` = Work.
    #[serde(rename = "semanticType")]
    pub semantic_type: i32,

    /// All unrecognised fields from the database, preserved verbatim.
    #[serde(flatten)]
    pub extra: std::collections::HashMap<String, serde_json::Value>,
}

// ── FocusStatus ───────────────────────────────────────────────────────────────

/// A snapshot of the system's current Focus / DND state.
///
/// Returned by [`FocusManager::status`][crate::FocusManager::status].
///
/// ```no_run
/// use macos_focus::FocusManager;
///
/// let mgr = FocusManager::new().unwrap();
/// let status = mgr.status().unwrap();
///
/// if status.active {
///     println!("Focus is ON: {}", status.mode.unwrap());
/// } else {
///     println!("Focus is OFF");
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusStatus {
    /// `true` when any Focus mode is currently active.
    pub active: bool,

    /// The active mode, or `None` when `active` is `false`.
    pub mode: Option<FocusMode>,

    /// Which backend was used to read this status.
    pub source: StatusSource,
}

impl FocusStatus {
    pub(crate) fn inactive(source: StatusSource) -> Self {
        Self { active: false, mode: None, source }
    }

    pub(crate) fn active(mode: FocusMode, source: StatusSource) -> Self {
        Self { active: true, mode: Some(mode), source }
    }
}

impl fmt::Display for FocusStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.active {
            write!(
                f,
                "Focus active: {}",
                self.mode.as_ref().map(|m| m.display_name()).unwrap_or("unknown")
            )
        } else {
            write!(f, "Focus inactive")
        }
    }
}

// ── StatusSource ──────────────────────────────────────────────────────────────

/// Which mechanism was used to read the current Focus state.
///
/// Exposed on [`FocusStatus`] so callers can tell whether the status came
/// from the modern database or the legacy `defaults` query.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StatusSource {
    /// macOS 12+ Focus database — `~/Library/DoNotDisturb/DB/Assertions.json`.
    ///
    /// The status reflects the live contents of `storeAssertionRecords`.
    FocusDatabase,

    /// Legacy `defaults read com.apple.notificationcenterui doNotDisturb`.
    ///
    /// Used on macOS 10.15 – 11.x where the Focus DB does not exist.
    LegacyDefaults,
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifier_round_trips() {
        let modes = [
            FocusMode::DoNotDisturb,
            FocusMode::Work,
            FocusMode::Personal,
            FocusMode::Sleep,
            FocusMode::Driving,
            FocusMode::Fitness,
            FocusMode::Gaming,
            FocusMode::Mindfulness,
            FocusMode::Reading,
        ];
        for mode in &modes {
            assert_eq!(FocusMode::from_identifier(mode.identifier()), *mode,
                "round-trip failed for {mode}");
        }
    }

    #[test]
    fn unknown_identifier_becomes_custom() {
        let id = "com.apple.donotdisturb.mode.graduationcap.fill";
        assert_eq!(FocusMode::from_identifier(id), FocusMode::Custom(id.into()));
    }

    #[test]
    fn display_name_non_empty() {
        assert!(!FocusMode::DoNotDisturb.display_name().is_empty());
        assert!(!FocusMode::Custom("com.example.x".into()).display_name().is_empty());
    }
}
