# TECHNICAL ARCHITECTURE

## High-Level Shape

The project has four major layers:

1. Rust core domain and format code
2. Rust web/API layer
3. static frontend pages and state modules
4. SQLite plus sidecar persistence for the Bank

The same binary can act as:

- a CLI tool
- a local web server
- a device controller
- a bank import/export pipeline

That shared-core approach is one of the strongest design choices in the repo.

## Rust Core

The Rust side owns:

- CLI parsing
- MIDI device access
- TD-3 protocol exchange
- format parsing and serialization
- bank backup and bank package logic
- local catalog persistence

Important modules include:

- `src/config.rs`
- `src/app.rs`
- `src/td3_protocol.rs`
- `src/formats/*`
- `src/bank/*`
- `src/library/*`

## Application Icon

One artwork file feeds every surface that shows the app icon, so the
browser tab, the launcher window and the executable can never disagree.

- `ui/img/td3-control.png` is the 256x256 RGBA artwork. It is served to the
  browser as a `rel="icon"` link on all four pages, and `build.rs` decodes
  it into raw RGBA in `OUT_DIR` for the launcher window icon
  (`src/launcher/icon.rs`), which needs pixels rather than an encoded file.
- `ui/favicon.ico` holds the same artwork at 16, 24, 32, 48, 64, 128 and 256
  pixels. It answers the browser request for `/favicon.ico`, and on Windows
  targets `build.rs` compiles it into the executable resource table, which is
  what Explorer, the taskbar and a user-created shortcut read. ICO stores its
  images as uncompressed bitmaps, so the full ladder is around 370 KB.

Both files are embedded in the release binary by `rust-embed` along with the
rest of `ui/`, so a single-file distribution serves them with no siblings.

The Windows resource step needs a resource compiler (`rc.exe` from the
Windows SDK on MSVC hosts). Without one the build prints a cargo warning and
produces a working binary that carries the default Cargo icon.

Both files are generated from one high resolution master, so every size is a
single clean downscale rather than a chain of them. To replace the artwork,
point both commands at the new master:

```sh
magick MASTER.png -filter Lanczos -resize 256x256 -strip ui/img/td3-control.png
magick MASTER.png -filter Lanczos -define icon:auto-resize=256,128,64,48,32,24,16 ui/favicon.ico
```

## Runtime Configuration

`TD3_CONFIG.env` is the main runtime contract.

Config precedence is:

`CLI flag -> TD3_CONFIG.env -> bundled template`

This config controls:

- MIDI port matching
- timeout and retry behavior
- bind address and port
- scratch pattern
- UI defaults
- export defaults
- bank database path
- backup path
- sidecar path

The app writes the config file automatically on first run if it does not already exist.

## Web Server Layer

The web server lives in `src/web/mod.rs`.

It:

- initializes the library store
- builds a snapshot of UI config
- auto-connects to MIDI when possible
- serves HTML pages
- serves static frontend assets
- exposes JSON APIs under `/api`

The HTML pages are served through small handlers so the app can inject resolved config into the first paint instead of forcing the browser to bootstrap from a later fetch.

### API stability

The JSON routes under `/api` are the local web UI's internal API. They are documented here as architecture, not as a stable third-party integration contract.

The route groups currently cover:

- MIDI status, port listing, connect, disconnect, and sync source
- pattern load, save, import, export, parse-bank, preview, and export-pool
- transport start, stop, and BPM
- host-audition start, immediate update, next-cycle queue, and stop
- keyboard, scales, progression, and runtime config
- progression package export
- Bank items, snapshots, tags, scans, imports, compare, merge, related, duplicates, and audition
- Control-page queue handoff from the Bank

If external API stability becomes a release goal, add a dedicated `API.md` with versioning and compatibility rules before encouraging external clients to depend on these routes.

## Device Families

`src/device_protocol` names the hardware family behind a session (`DeviceFamily::Td3` or `DeviceFamily::DonnerB1`) and the typed pattern target (`DeviceTarget::Td3` with the group, pattern and side tuple, or `DeviceTarget::DonnerB1 { block }` for bank 0, block 0 to 127). The family comes from `MIDI_DEVICE_FAMILY` or the CLI, never from a port name or a firmware string.

The TD-3 protocol stays in `src/td3_protocol` and `src/midi_io`. The Donner B1 protocol lives in `src/donner_protocol` (frame validation, message builders and parsers, a B1-filtering exchange, read-only probe, verified write with acknowledgement and addressed readback) and `src/donner_pattern` (the 63-byte body codec and the conversion between the shared `Pattern` and a B1 memory image). `src/donner_backup.rs` writes the native 128-slot backup.

`midi_session::establish_midi_session` probes by family and every session records its family, clock source and `DeviceCapabilities`. Handlers resolve request addresses with `resolve_target`, which accepts the TD-3 tuple for a TD-3 session and `b1_slot` for a B1 session and rejects the other family's fields before any MIDI traffic. Two B1 settings are written by the app, both through typed setters with acknowledgement and settings readback, and both restored on disconnect to the value read at connect time: Clock Source is set to USB before LIVE playback, and Multi Trigger is set to `Off Slide` before host audition, the only mode in which an overlapping Note On glides to the new pitch (measured on firmware 1.1.2: `On` retriggers and jumps, `Off Legato` jumps without retrigger). Playback geometry is a `ClockProfile`: pulses per cell (6 for a straight TD-3 cell and every B1 cell, 8 for a TD-3 triplet cell) and the wire clock ratio, three quarters for a B1 triplet pattern, applied to pulse deadlines only while every reported tempo stays the logical BPM. The ratio in force follows the LIVE step lane: a lane whose profile has another ratio is held until the current lane's cycle boundary, the pulse where the B1 adopts the pattern written to its scratch slot. That boundary pulse fires on the old schedule; the clock thread re-anchors on it and the next interval uses the new ratio, exactly as a tempo change does. Backend-started LIVE playback seeds a timing-only lane so the first change also waits for the boundary.

## MIDI And Transport Model

The device model is more subtle than "open a port and send bytes".

### Session ownership

When idle, the app keeps a direct `MidiOutputConnection` in the active session.

### Playing state

When transport playback starts, a dedicated clock runner thread takes ownership of that output connection.

### Host audition scheduling

When `LIVE` is off, host audition sends scheduled MIDI Note On and Note Off messages without writing a scratch slot or starting the TD-3 sequencer. The audition runner owns the MIDI output connection while this path is active.

The start, immediate-update, and next-cycle queue requests accept an optional `gatePercent` value. The Rust request type also accepts `gate_percent`. Omitted values default to `50`, and handlers reject values outside `1..=100` with HTTP 400.

Host audition uses an explicit MIDI timeline variant that converts gate to the nearest whole MIDI tick, clamped between one tick and one full step. The gate applies to ordinary notes and the final tail of tied-note groups. Rest behavior, accent velocity, terminal slide duration, connected TD-3 slide overlap, and cycle duration remain unchanged. The legacy timeline and MIDI export builders keep their previous `50%` behavior.

An immediate update does not replace the schedule until currently sounding notes reach their existing Note Off. A next-cycle update uses the runner's schedule generation so a newer pattern, BPM, or gate pair supersedes older queued work without restarting playback or moving the browser highlight.

### Why that matters

The system still needs to support SysEx operations while playback is active, especially for progression mode where the next pattern may need to be queued before the device wraps.

That is why `with_sender` in `src/web/handlers.rs` can route output through either:

- the direct MIDI connection
- the clock runner's queued sender

This is one of the most important internal details in the project because it keeps live playback and live pattern updates from fighting each other.

### Sync source as device state

The TD-3's sequencer clock source (INT, USB, DIN, TRIG) is read from the device on every connect using SysEx command `0x75` (Get Configuration) and written using command `0x1B` (Set Sequencer Clock Source). The session state caches the current value so the UI can render the correct pill selection and the tri-state indicator without re-querying.

When `UI_AUTO_CONNECT_TO_MIDI=1`, `td3-control control` startup forces the source to USB so the UI's transport buttons drive the device by default. Runtime changes from the UI go through `POST /api/midi/sync-source`.

### Offline mode

When the pre-UI backup fails specifically with `PortNotFound`, `app::try_pre_ui_backup` maps the error to `Ok(None)` so `main` falls through to `web::start_server` with no active session. Other backup failures (timeout, busy, malformed reply, disk error) still abort startup. The web layer renders an OFFLINE banner instead of the scratch-pattern prompt and disables the transport, sync-source, and device-only handlers until a device appears.

When `UI_AUTO_CONNECT_TO_MIDI=0`, startup MIDI probing and the pre-UI backup are skipped deliberately. The web UI starts without an active device session, and the user can connect manually after the page opens.

## Scratch-Slot Contract

The scratch slot is the core hardware bridge.

Many features depend on it:

- main-page live update
- device-sequenced progression preview
- bank item audition
- device-sequenced pattern preview and transport workflows

By centralizing device-sequenced temporary playback around a declared scratch slot, the app makes those memory writes explicit. Host audition and keyboard note preview are separate MIDI-note paths that do not write pattern memory.

## Format Pipeline

The app has a broad format surface.

The `src/formats/` modules cover:

- TD-3 SysEx payloads
- JSON and TOML representations
- human-readable `steps.txt`
- MIDI import/export
- `.seq`
- `.pat`
- `.rbs`
- `.sqs`

That allows the same pattern model to move between:

- device memory
- text-based editing
- DAW workflows
- ReBirth and SynthTribe related formats
- bank backup packages

## Bank Persistence Strategy

The Bank uses a hybrid persistence model:

- SQLite is the authoritative metadata store
- sidecar files hold the 112-byte pattern payloads

This split gives the app two benefits:

- structured querying for items, snapshots, batches, tags, and relations
- fast raw-payload access for replay, compare, duplicate analysis, and export

The code explicitly documents SQLite as the primary source of truth while still maintaining an in-memory mirror for some mutation-heavy paths.

## Snapshot And Backup Safety

The app takes atomicity seriously in a few critical places.

### Pre-UI and pre-import backups

Bank backups are built entirely in memory, written as `.tmp`, flushed with `sync_all`, renamed atomically, hashed, and then renamed again to include a short SHA-256 marker.

### Progression package export

Progression ZIP export follows the same style:

- build full archive in memory
- write temp file
- flush
- rename to final archive

This keeps the filesystem from ending up with half-written deliverables after crashes.

## Frontend Architecture

The frontend is intentionally modular rather than framework-heavy.

Key characteristics:

- page-specific entry files
- explicit state modules
- small helper modules for transport, history, preview, export, and import flows
- sessionStorage and localStorage for lightweight persistence

The main page, progression page, and bank page all have different state models because they solve different problems.

The Control and Progression state modules share host-audition gate through the `td3_gate_percent` session key and the dependency-free `ui/js/shared/gate-control.js` module. The value is deliberately outside pattern models, saved formats, and persistent storage schemas.

That separation is a strength, not a weakness.

## Multipattern As An Architectural Pivot

The multipattern system is not only a feature. It changes the architecture of the main page.

Instead of a page built around one mutable pattern buffer, the main page becomes a stateful session with:

- structure
- selection semantics
- dual playback timelines
- import and replacement rules
- cross-page handoff

That is why so many higher-level flows become possible after it lands.

## Progression Package Layout

The progression package exporter in `src/web/package_export.rs` assembles a ZIP from:

- 4 acid patterns
- 4 active basslines
- optionally all 20 archetype basslines for combined bank exports

Combined formats place those patterns into deterministic slot layouts:

- acid patterns on A-side or Device 1
- basslines on B-side or Device 2

That mapping is what lets a generated progression become a reusable bank-like artifact rather than just a bag of unrelated files.

## Why The Architecture Works

The project works because it keeps the difficult boundaries explicit:

- config is explicit
- scratch-slot ownership is explicit
- playback ownership is explicit
- bank persistence is explicit
- atomic write paths are explicit

That clarity is what lets a relatively small codebase cover live device control, file conversion, pattern generation, and library management without collapsing into one large unstructured tool.

## See Also

- [MAIN](MAIN.md)
- [MULTIPATTERN TECHNOLOGY](MULTIPATTERN_TECHNOLOGY.md)
- [PROGRESSIONS](PROGRESSIONS.md)
- [BANK](BANK.md)
- [CLI](CLI.md)
- [FORMATS](FORMATS.md)
- [SETTINGS](SETTINGS.md)
- [FAQ](FAQ.md)
