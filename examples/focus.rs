//! focus — a single example covering the full macos-focus API.
//!
//! Usage:
//!   cargo run --example focus                  # print current status
//!   cargo run --example focus status           # same
//!   cargo run --example focus list             # list all configured modes
//!   cargo run --example focus enable dnd       # enable Do Not Disturb
//!   cargo run --example focus enable work      # enable Work focus
//!   cargo run --example focus enable sleep     # enable Sleep focus
//!   cargo run --example focus enable driving   # enable Driving focus
//!   cargo run --example focus enable <id>      # enable any modeIdentifier
//!   cargo run --example focus disable          # disable whatever is active
//!   cargo run --example focus toggle dnd       # toggle Do Not Disturb
//!   cargo run --example focus toggle work      # toggle Work focus

use macos_focus::{FocusManager, FocusMode};

fn main() -> macos_focus::FocusResult<()> {
    let mgr = FocusManager::new()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("status");

    match cmd {
        "status" => cmd_status(&mgr),
        "list"   => cmd_list(&mgr),
        "enable" => cmd_enable(&mgr, args.get(1).map(String::as_str)),
        "disable"=> cmd_disable(&mgr),
        "toggle" => cmd_toggle(&mgr, args.get(1).map(String::as_str)),
        other    => {
            eprintln!("unknown command: {other}");
            eprintln!("commands: status | list | enable <mode> | disable | toggle <mode>");
            std::process::exit(1);
        }
    }
}

// ── status ────────────────────────────────────────────────────────────────────

fn cmd_status(mgr: &FocusManager) -> macos_focus::FocusResult<()> {
    let status = mgr.status()?;
    println!("macOS {}", mgr.macos_version());

    if status.active {
        let mode = status.mode.as_ref().unwrap();
        println!("Focus:  ON  — {}", mode.display_name());
        println!("Identifier: {}", mode.identifier());
    } else {
        println!("Focus:  OFF");
    }

    Ok(())
}

// ── list ──────────────────────────────────────────────────────────────────────

fn cmd_list(mgr: &FocusManager) -> macos_focus::FocusResult<()> {
    let status = mgr.status()?;
    println!("macOS {}\n", mgr.macos_version());

    println!("Current: {}", if status.active {
        status.mode.as_ref().map(|m| m.display_name()).unwrap_or("unknown").to_owned()
    } else {
        "OFF".to_owned()
    });

    println!("\nConfigured Focus modes:");
    for (mode, info) in mgr.available_modes_detailed()? {
        let active = status.mode.as_ref() == Some(&mode);
        println!(
            "  {check} {name:<20}  symbol={symbol:<30}  id={id}",
            check  = if active { "▶" } else { " " },
            name   = info.name,
            symbol = info.symbol_image_name,
            id     = info.mode_identifier,
        );
    }

    Ok(())
}

// ── enable ────────────────────────────────────────────────────────────────────

fn cmd_enable(mgr: &FocusManager, arg: Option<&str>) -> macos_focus::FocusResult<()> {
    let mode = parse_mode(arg, "enable");
    println!("Enabling {}…", mode.display_name());
    mgr.enable(mode)?;
    print_status(mgr)
}

// ── disable ───────────────────────────────────────────────────────────────────

fn cmd_disable(mgr: &FocusManager) -> macos_focus::FocusResult<()> {
    println!("Disabling Focus…");
    mgr.disable()?;
    print_status(mgr)
}

// ── toggle ────────────────────────────────────────────────────────────────────

fn cmd_toggle(mgr: &FocusManager, arg: Option<&str>) -> macos_focus::FocusResult<()> {
    let mode = parse_mode(arg, "toggle");
    let was_active = mgr.is_active()?;
    println!("{} {}…", if was_active { "Disabling" } else { "Enabling" }, mode.display_name());
    mgr.toggle(mode)?;
    print_status(mgr)
}

// ── helpers ───────────────────────────────────────────────────────────────────

fn parse_mode(arg: Option<&str>, cmd: &str) -> FocusMode {
    let name = match arg {
        Some(s) => s,
        None => {
            eprintln!("usage: focus {cmd} <mode>");
            eprintln!("modes: dnd | work | personal | sleep | driving | fitness | gaming | mindfulness | reading | <modeIdentifier>");
            std::process::exit(1);
        }
    };
    match name.to_lowercase().as_str() {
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
}

fn print_status(mgr: &FocusManager) -> macos_focus::FocusResult<()> {
    let status = mgr.status()?;
    if status.active {
        let mode = status.mode.as_ref().unwrap();
        println!("Focus:  ON  — {}", mode.display_name());
    } else {
        println!("Focus:  OFF");
    }
    Ok(())
}
