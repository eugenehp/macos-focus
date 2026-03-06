//! # macos-focus
//!
//! A pure-Rust library for reading and controlling **macOS Focus Mode** and
//! **Do Not Disturb (DND)** — no Swift, no Objective-C, no private frameworks.
//!
//! ---
//!
//! ## How it works
//!
//! ### macOS 12+ (Monterey and later)
//!
//! Focus state is stored in two JSON files under `~/Library/DoNotDisturb/DB/`:
//!
//! | File | Purpose |
//! |------|---------|
//! | `Assertions.json` | Active assertions — one record per enabled Focus mode |
//! | `ModeConfigurations.json` | All configured modes (DND, Work, Sleep, …) |
//!
//! To **enable** a Focus mode this library:
//! 1. Reads `Assertions.json` to preserve the invalidation history.
//! 2. Writes a new [`AssertionRecord`][macos::database::AssertionRecord] into
//!    `storeAssertionRecords` with a fresh UUIDv4 and the current
//!    Apple-epoch timestamp.
//! 3. Posts a Cocoa [`DistributedNotificationCenter`][macos::darwin_notify]
//!    notification (`_NSDoNotDisturbEnabledNotification`) — the primary bus
//!    that Control Center and other apps listen to.
//! 4. Posts three legacy Darwin [`notify_post`][macos::darwin_notify] names as
//!    belt-and-suspenders.
//! 5. Restarts `donotdisturbd` (the dedicated DND daemon) via
//!    `launchctl kickstart -k` so it re-reads the file and pushes the new state
//!    to Control Center via XPC.
//!
//! To **disable**, it clears `storeAssertionRecords` (leaving the history
//! intact) and posts the same notifications with `_NSDoNotDisturbDisabledNotification`.
//!
//! ### macOS 10.15 – 11.x (Catalina / Big Sur)
//!
//! Uses the classic approach:
//! ```text
//! defaults -currentHost write com.apple.notificationcenterui doNotDisturb -boolean true
//! killall NotificationCenter
//! ```
//!
//! ---
//!
//! ## Platform support
//!
//! This crate is **macOS-only**.  All public types compile on every platform,
//! but methods that actually interact with the OS are gated on
//! `#[cfg(target_os = "macos")]` and return
//! [`FocusError::UnsupportedPlatform`] elsewhere.
//!
//! ---
//!
//! ## Quick start
//!
//! ```no_run
//! use macos_focus::{FocusManager, FocusMode};
//!
//! fn main() -> macos_focus::FocusResult<()> {
//!     let mgr = FocusManager::new()?;
//!
//!     // Print current state
//!     let status = mgr.status()?;
//!     println!("{status}");   // "Focus active: Do Not Disturb" or "Focus inactive"
//!
//!     // List all configured Focus modes on this Mac
//!     for mode in mgr.available_modes()? {
//!         println!("  • {mode}");
//!     }
//!
//!     // Enable Do Not Disturb
//!     mgr.enable(FocusMode::DoNotDisturb)?;
//!
//!     // …do work…
//!
//!     // Turn it back off
//!     mgr.disable()?;
//!
//!     Ok(())
//! }
//! ```
//!
//! ---
//!
//! ## Error handling
//!
//! Every fallible method returns [`FocusResult<T>`] — a type alias for
//! `Result<T, FocusError>`.
//!
//! ```no_run
//! use macos_focus::{FocusError, FocusManager, FocusMode};
//!
//! let mgr = FocusManager::new().unwrap();
//! match mgr.enable(FocusMode::DoNotDisturb) {
//!     Ok(())                                   => println!("enabled"),
//!     Err(FocusError::UnsupportedPlatform)     => eprintln!("macOS only"),
//!     Err(FocusError::DatabaseIo { path, .. }) => eprintln!("I/O error at {path:?}"),
//!     Err(e)                                   => eprintln!("error: {e}"),
//! }
//! ```

#![cfg_attr(docsrs, feature(doc_cfg))]
#![warn(missing_docs)]

pub mod error;
pub mod mode;

/// Internal macOS-specific backends.
///
/// You do not normally need to import these directly — use [`FocusManager`]
/// instead.  They are public so advanced callers can access the raw database
/// structs, version detection, and notification helpers.
#[cfg(target_os = "macos")]
pub mod macos;

pub use error::{FocusError, FocusResult};
pub use mode::{FocusMode, FocusStatus, ModeInfo, StatusSource};

// ── FocusManager ─────────────────────────────────────────────────────────────

/// The primary entry point for reading and controlling macOS Focus Mode.
///
/// Create one with [`FocusManager::new`], then call any of the methods below.
/// The manager detects the running macOS version on construction and selects
/// the appropriate backend automatically.
///
/// # Examples
///
/// ```no_run
/// use macos_focus::{FocusManager, FocusMode};
///
/// let mgr = FocusManager::new().unwrap();
///
/// // Query
/// println!("active: {}", mgr.is_active().unwrap());
/// println!("status: {}", mgr.status().unwrap());
///
/// // List all modes configured on this Mac
/// for mode in mgr.available_modes().unwrap() {
///     println!("  • {mode}  ({})", mode.identifier());
/// }
///
/// // Enable / disable
/// mgr.enable(FocusMode::Work).unwrap();
/// mgr.disable().unwrap();
///
/// // Toggle (on if off, off if on)
/// let new_status = mgr.toggle(FocusMode::DoNotDisturb).unwrap();
/// println!("after toggle: {new_status}");
/// ```
pub struct FocusManager {
    /// Detected macOS version — selects the modern Focus DB backend (≥ 12)
    /// vs. the legacy `defaults` backend (< 12).
    #[cfg(target_os = "macos")]
    version: macos::version::MacOsVersion,

    /// The `assertionClientIdentifier` written into new assertion records.
    ///
    /// Defaults to `"com.apple.focus.activity-manager"` which mimics the
    /// identifier Control Center uses when the user toggles Focus manually.
    /// Override with [`FocusManager::with_client_id`] if you want your own
    /// bundle identifier to appear in the assertion audit trail.
    client_id: String,
}

impl FocusManager {
    /// Create a new `FocusManager`.
    ///
    /// This runs `sw_vers -productVersion` once to detect the macOS version
    /// and chooses the appropriate backend.
    ///
    /// # Errors
    ///
    /// - [`FocusError::UnsupportedPlatform`] — not running on macOS.
    /// - [`FocusError::SubprocessSpawnError`] / [`FocusError::SubprocessFailed`]
    ///   — `sw_vers` could not be executed (should never happen on a normal
    ///   macOS installation).
    pub fn new() -> FocusResult<Self> {
        #[cfg(not(target_os = "macos"))]
        return Err(FocusError::UnsupportedPlatform);

        #[cfg(target_os = "macos")]
        {
            let version = macos::version::MacOsVersion::current()?;
            Ok(Self {
                version,
                client_id: "com.apple.focus.activity-manager".to_owned(),
            })
        }
    }

    /// Override the `assertionClientIdentifier` written into new assertion
    /// records (builder-style).
    ///
    /// The default value `"com.apple.focus.activity-manager"` is fine for
    /// most use-cases and mimics what Control Center itself writes.  Pass your
    /// own app's bundle identifier here if you want the audit trail in
    /// `Assertions.json` to reflect the real source.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use macos_focus::FocusManager;
    ///
    /// let mgr = FocusManager::new()
    ///     .unwrap()
    ///     .with_client_id("com.mycompany.myapp");
    /// ```
    pub fn with_client_id(mut self, id: impl Into<String>) -> Self {
        self.client_id = id.into();
        self
    }

    // ── Status ────────────────────────────────────────────────────────────────

    /// Return the current Focus / DND status.
    ///
    /// On macOS 12+ this reads `~/Library/DoNotDisturb/DB/Assertions.json`
    /// directly.  An empty `storeAssertionRecords` array means Focus is off.
    ///
    /// On macOS 10.15 – 11.x it runs:
    /// ```text
    /// defaults -currentHost read com.apple.notificationcenterui doNotDisturb
    /// ```
    ///
    /// # Errors
    ///
    /// - [`FocusError::UnsupportedPlatform`] on non-macOS.
    /// - [`FocusError::DatabaseIo`] if `Assertions.json` cannot be read.
    /// - [`FocusError::DatabaseParse`] if the file contains unexpected JSON.
    /// - [`FocusError::SubprocessFailed`] on legacy macOS if `defaults` fails.
    pub fn status(&self) -> FocusResult<FocusStatus> {
        #[cfg(not(target_os = "macos"))]
        return Err(FocusError::UnsupportedPlatform);

        #[cfg(target_os = "macos")]
        {
            if self.version.is_modern_focus() {
                macos::database::read_status()
            } else {
                macos::legacy::read_status()
            }
        }
    }

    /// Returns `true` when any Focus mode is currently active.
    ///
    /// Convenience wrapper around [`status`](Self::status).
    ///
    /// # Errors
    ///
    /// Same as [`status`](Self::status).
    pub fn is_active(&self) -> FocusResult<bool> {
        Ok(self.status()?.active)
    }

    // ── Available modes ───────────────────────────────────────────────────────

    /// Return all Focus modes that are configured on this Mac.
    ///
    /// On macOS 12+ this parses
    /// `~/Library/DoNotDisturb/DB/ModeConfigurations.json` and returns one
    /// [`FocusMode`] per key in `modeConfigurations`.
    ///
    /// On macOS 10.15 – 11.x only `[FocusMode::DoNotDisturb]` is returned
    /// because older systems do not have the Focus Mode feature.
    ///
    /// # Errors
    ///
    /// - [`FocusError::UnsupportedPlatform`] on non-macOS.
    /// - [`FocusError::DatabaseIo`] / [`FocusError::DatabaseParse`] if the
    ///   configuration file is unreadable or malformed.
    pub fn available_modes(&self) -> FocusResult<Vec<FocusMode>> {
        #[cfg(not(target_os = "macos"))]
        return Err(FocusError::UnsupportedPlatform);

        #[cfg(target_os = "macos")]
        {
            if self.version.is_modern_focus() {
                macos::database::read_mode_configurations()
            } else {
                Ok(vec![FocusMode::DoNotDisturb])
            }
        }
    }

    /// Return detailed metadata for every configured Focus mode.
    ///
    /// Each element pairs the [`FocusMode`] enum variant with the full
    /// [`ModeInfo`] struct parsed from `ModeConfigurations.json`.  `ModeInfo`
    /// contains the SF Symbol name, tint color, UUID, and every other field
    /// stored by the OS.
    ///
    /// Returns an empty `Vec` on macOS 10.15 – 11.x (no Focus Mode feature).
    ///
    /// # Errors
    ///
    /// Same as [`available_modes`](Self::available_modes).
    pub fn available_modes_detailed(&self) -> FocusResult<Vec<(FocusMode, ModeInfo)>> {
        #[cfg(not(target_os = "macos"))]
        return Err(FocusError::UnsupportedPlatform);

        #[cfg(target_os = "macos")]
        {
            if self.version.is_modern_focus() {
                macos::database::read_mode_configurations_detailed()
            } else {
                Ok(vec![])
            }
        }
    }

    // ── Enable ────────────────────────────────────────────────────────────────

    /// Enable the specified Focus mode.
    ///
    /// ## macOS 12+ behaviour
    ///
    /// 1. Reads `Assertions.json` to preserve the invalidation history.
    /// 2. Writes a new assertion record for `mode` with a fresh UUIDv4.
    /// 3. Posts `_NSDoNotDisturbEnabledNotification` on the Cocoa
    ///    `DistributedNotificationCenter` so Control Center updates immediately.
    /// 4. Posts legacy Darwin `notify_post` names as belt-and-suspenders.
    /// 5. Restarts `donotdisturbd` via `launchctl kickstart -k` so the daemon
    ///    re-reads the file and propagates state via XPC.
    ///
    /// ## macOS 10.15 – 11.x behaviour
    ///
    /// Runs `defaults write` + `killall NotificationCenter`.  Only Do Not
    /// Disturb is supported on these older systems; the `mode` argument is
    /// ignored.
    ///
    /// # Errors
    ///
    /// - [`FocusError::UnsupportedPlatform`] on non-macOS.
    /// - [`FocusError::DatabaseIo`] if `Assertions.json` cannot be written.
    /// - [`FocusError::SubprocessFailed`] on legacy macOS if `defaults` fails.
    pub fn enable(&self, _mode: FocusMode) -> FocusResult<()> {
        #[cfg(not(target_os = "macos"))]
        return Err(FocusError::UnsupportedPlatform);

        #[cfg(target_os = "macos")]
        {
            if self.version.is_modern_focus() {
                macos::database::enable_focus(&_mode, &self.client_id)?;
                // Notifications are best-effort; don't fail the call if they error.
                let _ = macos::darwin_notify::notify_all_changed(true);
                Ok(())
            } else {
                let _ = &_mode; // legacy path always enables DND regardless of mode
                macos::legacy::enable()
            }
        }
    }

    /// Enable Do Not Disturb.
    ///
    /// Convenience wrapper for `enable(FocusMode::DoNotDisturb)`.
    pub fn enable_do_not_disturb(&self) -> FocusResult<()> {
        self.enable(FocusMode::DoNotDisturb)
    }

    // ── Disable ───────────────────────────────────────────────────────────────

    /// Disable whichever Focus mode is currently active.
    ///
    /// On macOS 12+ this clears `storeAssertionRecords` in `Assertions.json`
    /// (leaving the invalidation history intact) and posts
    /// `_NSDoNotDisturbDisabledNotification`.
    ///
    /// On macOS 10.15 – 11.x it runs `defaults write doNotDisturb false` and
    /// restarts NotificationCenter.
    ///
    /// # Errors
    ///
    /// - [`FocusError::UnsupportedPlatform`] on non-macOS.
    /// - [`FocusError::DatabaseIo`] if `Assertions.json` cannot be written.
    /// - [`FocusError::SubprocessFailed`] on legacy macOS if `defaults` fails.
    pub fn disable(&self) -> FocusResult<()> {
        #[cfg(not(target_os = "macos"))]
        return Err(FocusError::UnsupportedPlatform);

        #[cfg(target_os = "macos")]
        {
            if self.version.is_modern_focus() {
                macos::database::disable_focus()?;
                let _ = macos::darwin_notify::notify_all_changed(false);
                Ok(())
            } else {
                macos::legacy::disable()
            }
        }
    }

    // ── Toggle ────────────────────────────────────────────────────────────────

    /// Toggle Focus Mode.
    ///
    /// - If **no** Focus mode is currently active, enables `mode`.
    /// - If **any** Focus mode is currently active, disables it (regardless of
    ///   which mode is on — use [`disable`](Self::disable) directly if you need
    ///   more control).
    ///
    /// Returns the [`FocusStatus`] *after* the toggle so callers can confirm
    /// the new state without a second call to [`status`](Self::status).
    ///
    /// # Errors
    ///
    /// Same as [`enable`](Self::enable) / [`disable`](Self::disable).
    pub fn toggle(&self, mode: FocusMode) -> FocusResult<FocusStatus> {
        if self.is_active()? {
            self.disable()?;
        } else {
            self.enable(mode)?;
        }
        self.status()
    }

    /// Toggle Do Not Disturb.
    ///
    /// Convenience wrapper for `toggle(FocusMode::DoNotDisturb)`.
    pub fn toggle_do_not_disturb(&self) -> FocusResult<FocusStatus> {
        self.toggle(FocusMode::DoNotDisturb)
    }

    // ── Shortcuts integration ─────────────────────────────────────────────────

    /// Run a named macOS Shortcut (macOS 12+ only).
    ///
    /// Executes `shortcuts run "<name>"` in a subprocess.  This is a
    /// supplemental escape-hatch for workflows that already have Shortcuts
    /// configured (e.g. `"Turn On Do Not Disturb"`).
    ///
    /// Prefer [`enable`](Self::enable) for programmatic control — it does not
    /// require the user to have any Shortcuts set up.
    ///
    /// # Errors
    ///
    /// - [`FocusError::UnsupportedPlatform`] on non-macOS.
    /// - [`FocusError::SubprocessFailed`] if the shortcut name is not found or
    ///   the `shortcuts` binary is unavailable.
    pub fn run_shortcut(&self, _name: &str) -> FocusResult<()> {
        #[cfg(not(target_os = "macos"))]
        return Err(FocusError::UnsupportedPlatform);

        #[cfg(target_os = "macos")]
        macos::shortcuts::run(_name)
    }

    /// List all Shortcuts available for the current user.
    ///
    /// Returns an empty `Vec` when the `shortcuts` CLI is not available
    /// (macOS < 12 or Xcode Command Line Tools not installed).
    ///
    /// # Errors
    ///
    /// - [`FocusError::UnsupportedPlatform`] on non-macOS.
    /// - [`FocusError::SubprocessFailed`] if `shortcuts list` fails
    ///   unexpectedly.
    pub fn list_shortcuts(&self) -> FocusResult<Vec<String>> {
        #[cfg(not(target_os = "macos"))]
        return Err(FocusError::UnsupportedPlatform);

        #[cfg(target_os = "macos")]
        macos::shortcuts::list()
    }

    // ── Diagnostics ───────────────────────────────────────────────────────────

    /// Return the detected macOS version string (e.g. `"15.3.0"`).
    ///
    /// Returns `"not macOS"` when compiled for a non-Apple target.
    pub fn macos_version(&self) -> String {
        #[cfg(target_os = "macos")]
        return self.version.to_string();

        #[cfg(not(target_os = "macos"))]
        "not macOS".to_owned()
    }

    /// Return the absolute path of the active Focus assertions database.
    ///
    /// Typically `~/<username>/Library/DoNotDisturb/DB/Assertions.json`.
    ///
    /// # Errors
    ///
    /// - [`FocusError::UnsupportedPlatform`] on non-macOS.
    /// - [`FocusError::HomeDirNotFound`] if `$HOME` is not set.
    pub fn assertions_path(&self) -> FocusResult<std::path::PathBuf> {
        #[cfg(not(target_os = "macos"))]
        return Err(FocusError::UnsupportedPlatform);

        #[cfg(target_os = "macos")]
        macos::database::assertions_path()
    }
}
