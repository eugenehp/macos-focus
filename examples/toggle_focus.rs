//! Toggle a Focus mode on/off from the command line.
//!
//! Usage:
//!   cargo run --example toggle_focus                     # toggles Do Not Disturb
//!   cargo run --example toggle_focus -- work             # toggles Work focus
//!   cargo run --example toggle_focus -- "custom.id.here" # any modeIdentifier

use macos_focus::{FocusManager, FocusMode};

fn main() -> macos_focus::FocusResult<()> {
    let mgr = FocusManager::new()?;

    // Parse optional CLI argument → Focus mode to toggle.
    let mode = std::env::args().nth(1).map_or(FocusMode::DoNotDisturb, |arg| {
        match arg.to_lowercase().as_str() {
            "dnd" | "donotdisturb" | "do-not-disturb" => FocusMode::DoNotDisturb,
            "work"        => FocusMode::Work,
            "personal"    => FocusMode::Personal,
            "sleep"       => FocusMode::Sleep,
            "driving"     => FocusMode::Driving,
            "fitness"     => FocusMode::Fitness,
            "gaming"      => FocusMode::Gaming,
            "mindfulness" => FocusMode::Mindfulness,
            "reading"     => FocusMode::Reading,
            other         => FocusMode::Custom(other.to_owned()),
        }
    });

    println!("macOS {}", mgr.macos_version());

    let before = mgr.status()?;
    println!("Before : {before}");

    let after = mgr.toggle(mode)?;
    println!("After  : {after}");

    Ok(())
}
