//! macOS-specific backends for Focus Mode control.
//!
//! These modules are only compiled on `target_os = "macos"`.  Normal callers
//! should use [`FocusManager`][crate::FocusManager] instead of importing these
//! directly.  They are public so advanced use-cases can access raw database
//! structs, version detection helpers, and the notification API.

/// Posting Cocoa `DistributedNotificationCenter` and Darwin `notify_post`
/// notifications after a Focus state change.
pub mod darwin_notify;

/// Read/write `Assertions.json` and `ModeConfigurations.json`.
pub mod database;

/// Legacy Do Not Disturb control via `defaults` (macOS 10.15 – 11.x).
pub mod legacy;

/// Optional integration with the `shortcuts` CLI (macOS 12+).
pub mod shortcuts;

/// macOS version detection via `sw_vers`.
pub mod version;
