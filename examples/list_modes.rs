//! List every Focus mode configured on this Mac, with full detail from
//! ModeConfigurations.json.
//!
//! Run with:
//!   cargo run --example list_modes

use macos_focus::FocusManager;

fn main() -> macos_focus::FocusResult<()> {
    let mgr = FocusManager::new()?;
    println!("macOS {}\n", mgr.macos_version());

    // ── Current status ───────────────────────────────────────────────────────
    let status = mgr.status()?;
    println!("Current status: {status}\n");

    // ── Available modes (simple) ─────────────────────────────────────────────
    println!("Configured Focus modes (simple):");
    for mode in mgr.available_modes()? {
        let active_marker = if status.mode.as_ref() == Some(&mode) {
            " ◀ active"
        } else {
            ""
        };
        println!("  • {mode}  ({}){active_marker}", mode.identifier());
    }

    // ── Available modes (detailed) ───────────────────────────────────────────
    println!("\nConfigured Focus modes (detailed):");
    for (mode, info) in mgr.available_modes_detailed()? {
        let active_marker = if status.mode.as_ref() == Some(&mode) { " ◀ ACTIVE" } else { "" };
        println!(
            "  [{semantic:>2}] {name:<20} symbol={symbol:<30} tint={tint}{active}",
            semantic = info.semantic_type,
            name    = info.name,
            symbol  = info.symbol_image_name,
            tint    = info.tint_color_name,
            active  = active_marker,
        );
        println!("         modeIdentifier = {}", info.mode_identifier);
        println!("         UUID           = {}", info.identifier);
    }

    Ok(())
}
