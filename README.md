# macos-focus

A pure-Rust library for reading and controlling macOS **Focus Mode** and
**Do Not Disturb** — no Swift, no Objective-C, no private frameworks required.

```bash
cargo add macos-focus
```

---

## Quick start

```rust
use macos_focus::{FocusManager, FocusMode};

fn main() -> macos_focus::FocusResult<()> {
    let mgr = FocusManager::new()?;

    // Current state
    println!("{}", mgr.status()?);   // "Focus active: Do Not Disturb" or "Focus inactive"

    // All modes configured on this Mac
    for mode in mgr.available_modes()? {
        println!("  • {mode}  ({})", mode.identifier());
    }

    // Enable / disable
    mgr.enable(FocusMode::DoNotDisturb)?;
    mgr.disable()?;

    // Toggle (on→off, off→on)
    mgr.toggle(FocusMode::Work)?;

    Ok(())
}
```

---

## CLI example

A ready-to-run example is included:

```bash
cargo run --example focus                   # print current status
cargo run --example focus status            # same
cargo run --example focus list              # list all configured modes with icons + tint colors
cargo run --example focus enable dnd        # enable Do Not Disturb
cargo run --example focus enable work       # enable Work
cargo run --example focus enable sleep      # enable Sleep
cargo run --example focus enable driving    # enable Driving
cargo run --example focus enable <id>       # any modeIdentifier string
cargo run --example focus disable           # disable whatever is active
cargo run --example focus toggle dnd        # toggle Do Not Disturb
cargo run --example focus toggle work       # toggle Work
```

---

## How it works

### macOS 12+ (Monterey / Ventura / Sonoma / Sequoia / Tahoe)

Focus state lives in two JSON files under `~/Library/DoNotDisturb/DB/`:

| File | Purpose |
|------|---------|
| `Assertions.json` | Active Focus assertions — one record when a mode is on, empty when off |
| `ModeConfigurations.json` | All configured modes (DND, Work, Sleep, …) with icon, color, and settings |

#### Enabling a Focus mode

1. Read `Assertions.json` to preserve the invalidation history.
2. Write a new `AssertionRecord` into `storeAssertionRecords`:
   - Fresh UUIDv4 as `assertionUUID`
   - Current Apple-epoch timestamp (`assertionStartDateTimestamp`)
   - Target `modeIdentifier` (e.g. `com.apple.donotdisturb.mode.default`)
   - `"user-action"` as the reason
3. Post **`_NSDoNotDisturbEnabledNotification`** on the Cocoa
   `DistributedNotificationCenter` — this is what Control Center and
   third-party apps (like Atoll/DynamicIsland) actually listen to.
4. Post three legacy Darwin `notify_post` names as belt-and-suspenders.
5. Restart `donotdisturbd` via `launchctl kickstart -k` so the daemon
   re-reads the file and pushes the new state to Control Center via XPC.
6. Restart `ControlCenter` so the menu-bar badge refreshes immediately.

#### Disabling a Focus mode

Clear `storeAssertionRecords` to an empty array, post
`_NSDoNotDisturbDisabledNotification`, and restart the same daemons.
The invalidation history (`storeInvalidationRecords`,
`storeInvalidationRequestRecords`) is always preserved.

### macOS 10.15 – 11.x (Catalina / Big Sur)

Uses the classic approach:

```
defaults -currentHost write com.apple.notificationcenterui doNotDisturb -boolean true
killall NotificationCenter
```

Only Do Not Disturb is supported on these older systems; the Focus Mode
feature was introduced in Monterey.

---

## Mode identifiers

Confirmed against live macOS 15.3 and macOS 26.3 installations:

| `FocusMode` variant | `modeIdentifier` string |
|---------------------|------------------------|
| `DoNotDisturb` | `com.apple.donotdisturb.mode.default` |
| `Work`         | `com.apple.focus.work` |
| `Personal`     | `com.apple.focus.personal` |
| `Sleep`        | `com.apple.sleep.sleep-mode` |
| `Driving`      | `com.apple.donotdisturb.mode.driving` |
| `Fitness`      | `com.apple.focus.fitness` |
| `Gaming`       | `com.apple.focus.gaming` |
| `Mindfulness`  | `com.apple.focus.mindfulness` |
| `Reading`      | `com.apple.focus.reading` |
| `Custom(s)`    | any string (user-created modes) |

> **macOS 26 note:** User-created custom modes use identifiers like
> `com.apple.donotdisturb.mode.<symbol>` (e.g.
> `com.apple.donotdisturb.mode.graduationcap.fill`). These are returned as
> `FocusMode::Custom(id)` by `available_modes()`.

---

## API reference

```
FocusManager::new()                 → detect OS version, return manager
FocusManager::with_client_id(id)   → override assertion bundle ID (builder)

// Query
.status()                          → FocusStatus { active, mode, source }
.is_active()                       → bool
.available_modes()                 → Vec<FocusMode>
.available_modes_detailed()        → Vec<(FocusMode, ModeInfo)>

// Control
.enable(mode)                      → write assertion + notify system
.enable_do_not_disturb()           → shorthand for enable(DoNotDisturb)
.disable()                         → clear assertion + notify system
.toggle(mode)                      → enable if off, disable if on → FocusStatus
.toggle_do_not_disturb()           → shorthand for toggle(DoNotDisturb)

// Shortcuts.app integration (macOS 12+)
.run_shortcut(name)                → run a named Shortcut
.list_shortcuts()                  → Vec<String>

// Diagnostics
.macos_version()                   → "15.3.0"
.assertions_path()                 → PathBuf to Assertions.json
```

`ModeInfo` (returned by `available_modes_detailed`) exposes:

```
.name               → "Do Not Disturb"
.identifier         → per-device UUID string
.mode_identifier    → "com.apple.donotdisturb.mode.default"
.symbol_image_name  → "moon.fill"         (SF Symbol name)
.tint_color_name    → "systemIndigoColor" (system color token)
.semantic_type      → 0                   (Apple internal numeric type)
.extra              → HashMap of any other fields in the file
```

---

## Error handling

Every fallible method returns `FocusResult<T>` — an alias for
`Result<T, FocusError>`.

```rust
use macos_focus::{FocusError, FocusManager, FocusMode};

match FocusManager::new()?.enable(FocusMode::DoNotDisturb) {
    Ok(())                                    => println!("enabled"),
    Err(FocusError::UnsupportedPlatform)      => eprintln!("macOS only"),
    Err(FocusError::DatabaseIo { path, .. })  => eprintln!("can't write {path:?}"),
    Err(FocusError::DatabaseParse { .. })     => eprintln!("unexpected JSON — please file an issue"),
    Err(e)                                    => eprintln!("error: {e}"),
}
```

---

## Notification buses

| Bus | API | Listeners |
|-----|-----|-----------|
| Cocoa Distributed | `CFNotificationCenterGetDistributedCenter` + `CFNotificationCenterPostNotification` | Control Center, lock screen, Atoll, any `NSDistributedNotificationCenter` subscriber |
| Darwin low-level | `notify_post(3)` from libSystem | Kernel-level, launchd |

The Cocoa bus is the primary one. The specific notification names are:

| Direction | Name |
|-----------|------|
| Enable  | `_NSDoNotDisturbEnabledNotification`  |
| Disable | `_NSDoNotDisturbDisabledNotification` |

---

## Platform support

| Target | Status |
|--------|--------|
| macOS 12+ | ✅ Full support (Focus database + Cocoa notifications) |
| macOS 10.15 – 11.x | ✅ Legacy support (defaults + killall NotificationCenter) |
| Linux / Windows | ⚠️ Compiles but every method returns `FocusError::UnsupportedPlatform` |

---

## Caveats

- **No special entitlement required.** `~/Library/DoNotDisturb/DB/` is a
  user-owned directory; any process running as the logged-in user can read
  and write it.
- **SIP does not protect these files.** They are in the user's home
  directory, not a system path.
- **UI latency** is typically under one second. The menu-bar moon icon
  updates after `donotdisturbd` restarts (~300 ms) and `ControlCenter`
  relaunches (~500 ms).
- Apple may change the JSON schema or notification names in a future macOS
  release. Open an issue with the contents of your
  `~/Library/DoNotDisturb/DB/` files if something breaks.

---

## License

MIT