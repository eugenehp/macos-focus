//! Enable Do Not Disturb, wait 10 seconds, then disable it.
//!
//! Run with:
//!   cargo run --example enable_dnd

use macos_focus::{FocusManager, FocusMode};
use std::time::Duration;

fn main() -> macos_focus::FocusResult<()> {
    let mgr = FocusManager::new()?;
    println!("macOS {}", mgr.macos_version());

    // ── Print current state ──────────────────────────────────────────────────
    let before = mgr.status()?;
    println!("Before: {before}");

    // ── Enable DND ───────────────────────────────────────────────────────────
    println!("\nEnabling Do Not Disturb…");
    mgr.enable(FocusMode::DoNotDisturb)?;

    let after_enable = mgr.status()?;
    println!("After enable: {after_enable}");

    // ── Wait ─────────────────────────────────────────────────────────────────
    println!("\nSleeping 10 seconds… check Control Center in the menu bar.");
    std::thread::sleep(Duration::from_secs(10));

    // ── Disable DND ──────────────────────────────────────────────────────────
    println!("\nDisabling Focus…");
    mgr.disable()?;

    let after_disable = mgr.status()?;
    println!("After disable: {after_disable}");

    Ok(())
}
