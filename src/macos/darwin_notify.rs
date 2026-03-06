/// Notify the system of Focus / DND state changes.
///
/// ## Two notification buses
///
/// | Bus | API | Who listens |
/// |-----|-----|-------------|
/// | Darwin (low-level) | `notify_post(3)` from libSystem | kernel-level, launchd |
/// | Distributed (Cocoa) | `CFNotificationCenterGetDistributedCenter` | Control Center, any NSDistributedNotificationCenter observer, third-party apps |
///
/// The Cocoa DistributedNotificationCenter is the **primary** bus for Focus
/// state changes.  Control Center and apps like Atoll (DynamicIsland) subscribe
/// to `_NSDoNotDisturbEnabledNotification` / `_NSDoNotDisturbDisabledNotification`
/// on that bus.  Darwin `notify_post` alone is not sufficient to update the
/// menu-bar moon icon.
///
/// ## Daemon restart
///
/// After writing `Assertions.json` and posting notifications we also restart
/// `donotdisturbd` — the dedicated DND/Focus daemon — so it re-reads the
/// on-disk state and propagates it via its own XPC channels (which feed
/// ControlCenter's badge).
use crate::error::FocusResult;
use std::ffi::CString;
use std::process::Command;

// ── Darwin notify_post FFI ────────────────────────────────────────────────────

#[link(name = "System", kind = "framework")]
extern "C" {
    fn notify_post(name: *const libc::c_char) -> u32;
}

fn darwin_post(name: &str) {
    if let Ok(c) = CString::new(name) {
        unsafe { notify_post(c.as_ptr()) };
    }
}

// ── CoreFoundation DistributedNotificationCenter FFI ─────────────────────────

// All CF opaque types are represented as raw pointers to c_void.
type CFTypeRef = *const libc::c_void;
type CFStringRef = CFTypeRef;
type CFNotificationCenterRef = *mut libc::c_void;
type CFStringEncoding = u32;

/// UTF-8 string encoding constant (`kCFStringEncodingUTF8`).
const K_CF_STRING_ENCODING_UTF8: CFStringEncoding = 0x0800_0100;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFNotificationCenterGetDistributedCenter() -> CFNotificationCenterRef;

    fn CFNotificationCenterPostNotification(
        center: CFNotificationCenterRef,
        name:   CFStringRef,
        object: CFStringRef,   // NULL = no object filter
        user_info: CFTypeRef,  // NULL = no userInfo payload
        deliver_immediately: u8,
    );

    fn CFStringCreateWithCString(
        alloc:    CFTypeRef,       // NULL = default allocator
        c_str:    *const libc::c_char,
        encoding: CFStringEncoding,
    ) -> CFStringRef;

    fn CFRelease(cf: CFTypeRef);
}

/// Post a Cocoa `NSDistributedNotificationCenter` notification.
///
/// This is how Focus-state changes are broadcast to Control Center, the menu
/// bar moon icon, and third-party apps such as Atoll/DynamicIsland.
///
/// # Safety
/// All pointers come from the CoreFoundation framework and are managed here
/// with paired `CFRelease` calls.
fn distributed_post(name: &str) {
    let Ok(c_name) = CString::new(name) else { return };

    unsafe {
        let center = CFNotificationCenterGetDistributedCenter();
        if center.is_null() { return; }

        let cf_name = CFStringCreateWithCString(
            std::ptr::null(),
            c_name.as_ptr(),
            K_CF_STRING_ENCODING_UTF8,
        );
        if cf_name.is_null() { return; }

        CFNotificationCenterPostNotification(
            center,
            cf_name,
            std::ptr::null(), // no object
            std::ptr::null(), // no userInfo
            1,                // deliverImmediately = YES
        );

        CFRelease(cf_name);
    }
}

// ── Notification name constants ───────────────────────────────────────────────

/// Distributed notification posted when any Focus mode is activated.
/// Observed by Control Center, Atoll, and any `NSDistributedNotificationCenter` listener.
const DND_ENABLED: &str  = "_NSDoNotDisturbEnabledNotification";

/// Distributed notification posted when Focus mode is deactivated.
const DND_DISABLED: &str = "_NSDoNotDisturbDisabledNotification";

// Legacy Darwin notify_post names (belt-and-suspenders).
const DARWIN_DND_CHANGED:       &str = "com.apple.notificationcenter.dnd.state.changed";
const DARWIN_ASSERTION_CHANGED: &str = "com.apple.focus.assertion.state.changed";
const DARWIN_STATUS_CHANGED:    &str = "com.apple.focus.status.changed";

// ── Daemon restart ────────────────────────────────────────────────────────────

/// Restart `donotdisturbd` — the dedicated DND/Focus daemon — so it re-reads
/// `Assertions.json` and pushes updated state to ControlCenter via XPC.
///
/// Falls back to restarting `ControlCenter` directly if the daemon label is not
/// found (older or future macOS).
fn restart_dnd_daemon() {
    let uid = current_uid();
    let domain = format!("gui/{uid}");

    // Primary: the dedicated DND daemon (macOS 12+).
    kickstart(&domain, "com.apple.donotdisturbd");

    // Belt-and-suspenders: also restart ControlCenter so its badge refreshes.
    kickstart(&domain, "com.apple.ControlCenter");
}

fn kickstart(domain: &str, label: &str) {
    let _ = Command::new("launchctl")
        .args(["kickstart", "-k", &format!("{domain}/{label}")])
        .output();
}

fn current_uid() -> String {
    Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|| "501".to_owned())
}

// ── Public API ────────────────────────────────────────────────────────────────

/// Post all Focus-change notifications and restart the DND daemon.
///
/// Call this after every write to `Assertions.json`.
///
/// `enabled` — `true` when a Focus mode was just turned on,
///             `false` when it was just turned off.
pub fn notify_all_changed(enabled: bool) -> FocusResult<()> {
    // 1. Cocoa DistributedNotificationCenter — the primary UI bus.
    if enabled {
        distributed_post(DND_ENABLED);
    } else {
        distributed_post(DND_DISABLED);
    }

    // 2. Legacy Darwin notify_post — belt-and-suspenders for kernel listeners.
    darwin_post(DARWIN_DND_CHANGED);
    darwin_post(DARWIN_ASSERTION_CHANGED);
    darwin_post(DARWIN_STATUS_CHANGED);

    // 3. Restart the DND daemon so it re-reads our file changes.
    restart_dnd_daemon();

    Ok(())
}
