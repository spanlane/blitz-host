# blitz-host

**Out-of-process control plane, live DOM inspection harness, and deterministic frame driver for Blitz & Dioxus Native desktop applications.**

[![Crates.io](https://img.shields.io/crates/v/blitz-host.svg)](https://crates.io/crates/blitz-host)
[![docs.rs](https://docs.rs/blitz-host/badge.svg)](https://docs.rs/blitz-host)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/spanlane/blitz-host/blob/main/LICENSE-MIT)

`blitz-host` provides an external control plane (comparable to Chrome DevTools Protocol or Playwright, but purpose-built for the native Blitz/Winit engine). It enables external test runners, CLI tools, and autonomous AI coding agents to attach to a running desktop application, inspect computed layout and semantic DOM trees, dispatch typed UI actions via native event plumbing, and deterministically synchronize with VSync frame execution.

---

## Key Capabilities

- **Local-First & Owner-Only Discovery**: Attaches over Unix Domain Sockets (UDS) with strict file permissions (`0o600` descriptor files and sockets in `$TMPDIR/blitz-host/`), dead PID reaping, and zero open network ports.
- **UI-Thread Safe DOM Inspection**: Safely traverses `blitz_dom::BaseDocument` on the main UI thread, extracting semantic tags, DOM IDs, WAI-ARIA roles, text nodes, and exact computed Stylo layout bounds (`[x, y, width, height]`).
- **Native Event Action Dispatching**: Executes typed synthetic actions (`Click { node_id }`) through `dioxus-native-dom`'s own event pipeline (`synthetic_click_event`) instead of synthetic coordinate hacks.
- **Deterministic VSync Frame Settling**: Provides `settle(frames)` and `settle_until(timeout, predicate)` to eliminate flaky timers and guarantee that layout passes and reactive state updates have fully settled.
- **Unified Facade & Decoupled Core**: `blitz-host` provides a clean top-level facade and CLI, while keeping protocol, transport, and bridge decoupled internally.

---

## Workspace Crates

| Crate | Purpose | Dependencies |
|---|---|---|
| [`blitz-host`](https://github.com/spanlane/blitz-host/tree/main/crates/blitz-host) | **Canonical top-level facade, CLI binary (`blitz-host`), and host lifecycle coordinator** | `protocol`, `transport`, `bridge`, `blitz-dom` |
| [`blitz-host-protocol`](https://github.com/spanlane/blitz-host/tree/main/crates/blitz-host-protocol) | Pure typed request/response schema (`Inspect`, `Act`, `Settle`, `SemanticNode`) | `serde`, `serde_json` only |
| [`blitz-host-transport`](https://github.com/spanlane/blitz-host/tree/main/crates/blitz-host-transport) | Local UDS server, client, and discovery library | `blitz-host-protocol`, `serde`, `libc` |
| [`blitz-host-bridge`](https://github.com/spanlane/blitz-host/tree/main/crates/blitz-host-bridge) | UI-thread adapter bridging `blitz_dom::BaseDocument` and frame-settle queues | `blitz-host-protocol`, `blitz-host-transport`, `blitz-dom` |

---

## Canonical CLI Control Tool: `blitz-host`

Because `blitz-host` currently depends on the `spanlane/blitz` git repository (`tag = "spanlane-main-v0.3.13"`), install the CLI from GitHub or run it directly from a local checkout:

```bash
# Install from GitHub
cargo install --git https://github.com/spanlane/blitz-host blitz-host

# Or run from workspace
cargo run -p blitz-host --bin blitz-host -- [SUBCOMMAND]
```

### 1. View Usage & Subcommands
```bash
blitz-host --help
```

### 2. Inspect Live Window or Subtree
```bash
# Returns full semantic DOM tree with computed layout bounds as deterministic JSON to stdout
blitz-host inspect

# Spill full DOM JSON to disk and output compact metadata summary on stdout
blitz-host inspect -o target/dom.json
blitz-host inspect "body" -o target/body.json

# Inspect a specific subtree starting at CSS selector or node ID
blitz-host inspect "#mouse-test-card"
blitz-host inspect --selector "#mouse-test-card"
blitz-host inspect 4294967464
blitz-host inspect --node 4294967464

# Target a specific host by PID
blitz-host inspect --pid 37462
```

### 3. Visual Screenshot Capture (Mandatory Output File)
```bash
# Full-window capture (returns metadata JSON on stdout; PNG saved to disk)
blitz-host capture -o target/screenshot.png

# Node / Subtree crop capture via CSS selector or node ID
blitz-host capture "#mouse-test-card" -o target/card.png
blitz-host capture --selector "#mouse-test-card" -o target/card.png
blitz-host capture 4294967464 -o target/card.png
blitz-host capture --node 4294967464 -o target/card.png
```

### 4. Interactive UI Actions with Auto-Settle
```bash
# Focus an input element via CSS selector or node ID
blitz-host focus "#test-input"
blitz-host focus 4294967403

# Set input value via CSS selector or node ID
blitz-host set-value "#test-input" "Hello Native"
blitz-host set-value 4294967403 "Hello Native"

# Dispatch keyboard shortcut with compound modifiers
blitz-host key cmd+a
blitz-host key shift+tab
blitz-host key enter

# Dispatch pointer events via mouse namespace (accepts selectors or node IDs)
blitz-host mouse click "#test-interaction-button"
blitz-host mouse click 4294967402
blitz-host mouse move "#mouse-test-card"
blitz-host mouse down "#mouse-test-card"
blitz-host mouse up "#mouse-test-card"
blitz-host mouse wheel "#test-scroll-container" --dy 50
blitz-host mouse drag "#mouse-test-card" "#test-input"
```

---

## Rust Client API (`DebugClient`)

```rust
use blitz_host::prelude::*;
use std::time::Duration;

// 1. Discover and connect to active Blitz desktop window
let mut client = DebugClient::connect_discovered(None)?;

// 2. Inspect live semantic DOM tree via CSS selector or full window
let sub_tree = client.inspect_target("#test-input")?;

// 3. Dispatch click via CSS selector and auto-settle frames
client.click_target("#test-interaction-button")?;
client.settle(2)?;

// 4. Verify resulting UI state change deterministically
client.settle_until(Duration::from_secs(3), |snap| {
    snap.nodes.iter().any(|n| n.text.as_deref() == Some("Clicked 1 times"))
})?;
```

---

## Host-Side Integration (`BlitzHost`)

Dioxus Native applications can enable `blitz-host` declaratively via the `BlitzHost` wrapper component without manual frame loops or socket boilerplate.

> **Feature Requirement**: `BlitzHost` (and `blitz_host::dispatch`) requires enabling the `dioxus-native` feature on `blitz-host`:
>
> ```toml
> [dependencies]
> blitz-host = { git = "https://github.com/spanlane/blitz-host", features = ["dioxus-native"] }
> ```

```rust
use blitz_host::BlitzHost;
use dioxus_native::prelude::*;

fn main() {
    // Optional: explicitly register app metadata when running with debug control enabled
    blitz_host::init_if_debug("my-app", env!("CARGO_PKG_VERSION"));

    dioxus_native::launch(App);
}

#[component]
fn App() -> Element {
    rsx! {
        BlitzHost {
            // Your Dioxus Native UI here
        }
    }
}
```

For non-Dioxus Blitz hosts, use `HostControl::init_global(...)` and `HostControl::service_global_frame(...)` directly inside your own window redraw loop.

---

## License

Licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](https://github.com/spanlane/blitz-host/blob/main/LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
- MIT license ([LICENSE-MIT](https://github.com/spanlane/blitz-host/blob/main/LICENSE-MIT) or http://opensource.org/licenses/MIT)

at your option.
