//! # blitz-host
//!
//! Canonical CLI control plane and inspection tool for live Blitz desktop applications.
//! Provides out-of-process inspection, process listing, and action dispatching.

use std::path::PathBuf;

use blitz_host::client::{DebugClient, TargetSelector};
use blitz_host::protocol::{ElementTarget, InspectRequest, KeyModifiers, QueryRequest, ScrollBlock};

fn print_main_help() {
    println!(
        r##"blitz-host: Out-of-process control plane for live Blitz desktop applications.

USAGE:
    blitz-host <SUBCOMMAND>

SUBCOMMANDS:
    list [OPTIONS]                 List active, reachable Blitz desktop host processes (JSON)
    inspect [TARGET] [OPTIONS]     Inspect live window semantic DOM & layout tree (JSON)
    query <SELECTOR> [OPTIONS]     Query all matching elements in live DOM in document order (JSON)
    capture [TARGET] -o <FILE>     Capture live visual screenshot or node crop (mandatory -o, JSON)
    resize <WIDTH> <HEIGHT>        Resize live window to logical CSS pixel dimensions (JSON)
    focus <TARGET> [OPTIONS]       Focus target element (auto-settles, JSON)
    scroll-into-view <TARGET> [OPTIONS]  Scroll target element into the viewport (JSON)
    set-value <TARGET> <VALUE>     Set text value of an input element (auto-settles, JSON)
    key <KEY_SPEC> [OPTIONS]       Dispatch key event (e.g. cmd+a, shift+tab, enter) (JSON)
    mouse <SUBCOMMAND> [OPTIONS]   Pointer and mouse interactions (click, move, down, up, wheel, drag) (JSON)

ARGUMENTS:
    [TARGET]                       Target element specified by numeric node ID or CSS selector
                                   (e.g. 4294967402, "#test-input", "button.primary")

OPTIONS:
    -h, --help                     Print help information
    -V, --version                  Print version information

Run 'blitz-host <SUBCOMMAND> --help' for more information on a specific subcommand.

EXAMPLES:
    # 1. List active host processes (always JSON)
    blitz-host list

    # 2. Inspect the live DOM and layout tree (always JSON)
    blitz-host inspect
    blitz-host inspect 4294967464
    blitz-host inspect "#test-input"
    blitz-host inspect --pid 37462

    # 3. Capture visual screenshot to required output path
    blitz-host capture -o target/screenshot.png
    blitz-host capture 4294967464 -o target/card.png
    blitz-host capture "#mouse-test-card" -o target/card.png

    # 4. Focus, and set value using selectors or IDs
    blitz-host focus "#test-input"
    blitz-host set-value "#test-input" "Hello Blitz"

    # 5. Keyboard shortcuts with compound expressions
    blitz-host key enter
    blitz-host key cmd+a
    blitz-host key command+shift+z

    # 6. Mouse interactions via mouse namespace using selectors or IDs
    blitz-host mouse click "#test-interaction-button"
    blitz-host mouse move "#mouse-test-card"
    blitz-host mouse wheel "#test-scroll-container" --dy 50
    blitz-host mouse drag "#mouse-test-card" "#test-input"
"##
    );
}

fn print_capture_help() {
    println!(
        r##"blitz-host-capture: Capture live rendered visual screenshot (PNG).

USAGE:
    blitz-host capture [TARGET] -o <PATH> [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    [TARGET]             Optional target element specified by numeric node ID or CSS selector
                         to crop capture to its visual bounds (e.g. 4294967464, "#mouse-test-card").
    [DESCRIPTOR_PATH]    Path to host descriptor JSON file or UDS socket.
                         If omitted, auto-discovers the active running Blitz window.

OPTIONS:
    -o, --output <PATH>  Output PNG file path (REQUIRED)
    --node, -n <NODE_ID> Target specific node/subtree by ID to crop capture
    --selector, -s <SEL> Target specific node/subtree by CSS selector to crop capture
        --pid <PID>      Target specific host process by OS process ID
        --window <ID>    Target specific window ID (optional, defaults to primary window)
    -h, --help           Print help information

OUTPUT:
    Always returns compact metadata JSON on stdout (no inline base64 blobs):
    {{
      "success": true,
      "filePath": "target/card.png",
      "width": 618,
      "height": 40,
      "format": "png",
      "nodeId": 4294967464,
      "bytes": 7443
    }}

EXAMPLES:
    # 1. Capture full window screenshot to specified file
    blitz-host capture -o target/full_window.png

    # 2. Capture specific element/subtree cropped to its bounds via ID or selector
    blitz-host capture 4294967464 -o target/card.png
    blitz-host capture "#mouse-test-card" -o target/card.png
    blitz-host capture --selector "#mouse-test-card" -o target/card.png

    # 3. Target specific process ID
    blitz-host capture "#mouse-test-card" -o target/card.png --pid 37462
"##
    );
}

fn print_list_help() {
    println!(
        r##"blitz-host-list: List active, reachable Blitz desktop host processes.

USAGE:
    blitz-host list [OPTIONS]

OPTIONS:
    -h, --help               Print help information

OUTPUT:
    Always outputs list in raw JSON array format on stdout.

EXAMPLES:
    blitz-host list
"##
    );
}

fn print_inspect_help() {
    println!(
        r##"blitz-host-inspect: Inspect live Blitz window semantic DOM and layout tree.

USAGE:
    blitz-host inspect [TARGET] [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    [TARGET]                 Optional root element specified by numeric node ID or CSS selector
                             to inspect only a specific subtree (e.g. 4294967464, "#test-input", "body").
    [DESCRIPTOR_PATH]        Path to host descriptor JSON file or UDS socket.
                             If omitted, auto-discovers the active running Blitz window.

OPTIONS:
    -o, --output <PATH>      Save full formatted DOM JSON to file and print compact metadata on stdout
    --node, -n <NODE_ID>     Target specific root node/subtree ID
    --selector, -s <SEL>     Target specific root element by CSS selector
    --include-attributes     Include all HTML attributes on each returned SemanticNode
        --pid <PID>          Target specific host process by OS process ID
        --window <ID>        Target specific window ID (optional, defaults to primary window)
    -h, --help               Print help information

OUTPUT:
    When -o/--output is omitted: prints full InspectResponse JSON to stdout.
    When -o/--output <PATH> is provided: saves full JSON to disk and prints compact metadata JSON to stdout.

EXAMPLES:
    blitz-host inspect
    blitz-host inspect -o dom.json
    blitz-host inspect 4294967464
    blitz-host inspect "#test-input"
    blitz-host inspect "body" -o target/body.json
    blitz-host inspect --selector "#test-input"
    blitz-host inspect --pid 37462
"##
    );
}

fn print_click_help() {
    println!(
        r##"blitz-host-mouse-click: Dispatch synthetic click to a live Blitz window element.

USAGE:
    blitz-host mouse click <TARGET> [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    <TARGET>                 Target element specified by numeric node ID or CSS selector
                             (e.g. 4294967402, "#test-interaction-button")
    [DESCRIPTOR_PATH]        Path to host descriptor JSON (auto-discovered if omitted)

OPTIONS:
    --node, -n <NODE_ID>     Target specific node ID
    --selector, -s <SEL>     Target specific element by CSS selector
        --no-settle          Skip post-action 2-frame settle wait
        --pid <PID>          Target specific host process by OS process ID
        --window <ID>        Target specific window ID (optional, defaults to primary window)
    -h, --help               Print help information

NOTE:
    Automatically settles 2 VSync frames after dispatching the click
    to ensure reactive state changes and layout recalculations have completed.
    Returns typed ActionResponse JSON on stdout.

EXAMPLES:
    blitz-host mouse click 4294967402
    blitz-host mouse click "#test-interaction-button"
    blitz-host mouse click --selector "#test-interaction-button" --pid 37462
"##
    );
}

fn print_focus_help() {
    println!(
        r##"blitz-host-focus: Focus a target element in a live Blitz window.

USAGE:
    blitz-host focus <TARGET> [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    <TARGET>                 Target element specified by numeric node ID or CSS selector
                             (e.g. 4294967405, "#test-input")
    [DESCRIPTOR_PATH]        Path to host descriptor JSON (auto-discovered if omitted)

OPTIONS:
    --node, -n <NODE_ID>     Target specific node ID
    --selector, -s <SEL>     Target specific element by CSS selector
        --pid <PID>          Target specific host process by OS process ID
        --window <ID>        Target specific window ID (optional, defaults to primary window)
    -h, --help               Print help information

NOTE:
    Automatically settles 2 VSync frames after dispatching focus
    to ensure focus styling and event propagation have completed.
    Returns typed ActionResponse JSON on stdout.

EXAMPLES:
    blitz-host focus 4294967405
    blitz-host focus "#test-input"
    blitz-host focus --selector "#test-input" --pid 37462
"##
    );
}

fn print_scroll_into_view_help() {
    println!(
        r##"blitz-host-scroll-into-view: Scroll a target element into the viewport of a live Blitz window.

USAGE:
    blitz-host scroll-into-view <TARGET> [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    <TARGET>                 Target element specified by numeric node ID or CSS selector
    [DESCRIPTOR_PATH]        Path to host descriptor JSON (auto-discovered if omitted)

OPTIONS:
    --node, -n <NODE_ID>     Target specific node ID
    --selector, -s <SEL>     Target specific element by CSS selector
    --block <ALIGNMENT>      Block-axis alignment: nearest (default), start, center, end
        --pid <PID>          Target specific host process by OS process ID
        --window <ID>        Target specific window ID (optional, defaults to primary window)
    -h, --help               Print help information

NOTE:
    Uses instant, nearest-edge alignment, then settles 2 VSync frames.
    Returns typed ActionResponse JSON on stdout.

EXAMPLES:
    blitz-host scroll-into-view "#footer"
    blitz-host scroll-into-view --node 4294967405 --pid 37462
"##
    );
}

fn print_set_value_help() {
    println!(
        r##"blitz-host-set-value: Set text value on an input element in a live Blitz window.

USAGE:
    blitz-host set-value <TARGET> <VALUE> [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    <TARGET>                 Target element specified by numeric node ID or CSS selector
                             (e.g. 4294967405, "#test-input")
    <VALUE>                  Text string to inject into the input element
    [DESCRIPTOR_PATH]        Path to host descriptor JSON (auto-discovered if omitted)

OPTIONS:
    --node, -n <NODE_ID>     Target specific node ID
    --selector, -s <SEL>     Target specific element by CSS selector
        --pid <PID>          Target specific host process by OS process ID
        --window <ID>        Target specific window ID (optional, defaults to primary window)
    -h, --help               Print help information

NOTE:
    Automatically settles 2 VSync frames after setting the value
    to ensure reactive signal updates and layout recalculations have completed.
    Returns typed ActionResponse JSON on stdout.

EXAMPLES:
    blitz-host set-value 4294967405 "Hello Blitz"
    blitz-host set-value "#test-input" "Hello Blitz"
    blitz-host set-value --selector "#test-input" "Hello Blitz" --pid 37462
"##
    );
}

fn print_key_help() {
    println!(
        r##"blitz-host-key: Dispatch a synthetic key event to a live Blitz window.

USAGE:
    blitz-host key <KEY_SPEC> [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    <KEY_SPEC>               Key name or compound specifier:
                             - Navigation & Actions: tab, enter, return, space, escape, esc, backspace, delete, del
                             - Arrow Keys: arrowleft, left, arrowright, right, arrowup, up, arrowdown, down
                             - Shortcuts: cmd+a, command+shift+z, ctrl+c, alt+arrowup
                             - Modifiers supported in specifier: cmd, command, meta, super, shift, ctrl, control, alt, opt, option
                             (Tokens and named keys are case-insensitive)
    [DESCRIPTOR_PATH]        Path to host descriptor JSON (auto-discovered if omitted)

OPTIONS:
    --node, -n <NODE_ID>     Target specific node ID
    --selector, -s <SEL>     Target specific element by CSS selector
        --no-settle          Skip post-action 2-frame settle wait
        --pid <PID>          Target specific host process by OS process ID
        --window <ID>        Target specific window ID (optional, defaults to primary window)
    -h, --help               Print help information

NOTE:
    Automatically settles 2 VSync frames after dispatching the key
    to ensure reactive updates and layout recalculations have completed.
    Returns typed ActionResponse JSON on stdout.

EXAMPLES:
    # 1. Focus traversal & navigation
    blitz-host key tab
    blitz-host key shift+tab
    blitz-host key escape
    blitz-host key enter

    # 2. Text editing & Shortcuts
    blitz-host key cmd+a
    blitz-host key command+shift+z
    blitz-host key a --selector "#test-input"
    blitz-host key backspace --node 4294967405
"##
    );
}

fn print_mouse_namespace_help() {
    println!(
        r##"blitz-host-mouse: Pointer and mouse interaction controls for live Blitz windows.

USAGE:
    blitz-host mouse <SUBCOMMAND> [OPTIONS]

SUBCOMMANDS:
    click <TARGET> [OPTIONS]       Dispatch synthetic click to element (auto-settles)
    move [TARGET] [OPTIONS]        Move cursor to element or explicit coordinates (triggers hover)
    down [TARGET] [OPTIONS]        Press mouse button down on element or coordinates
    up [TARGET] [OPTIONS]          Release mouse button on element or coordinates
    wheel [TARGET] [OPTIONS]       Dispatch mouse wheel / scroll delta (requires --dy)
    drag <FROM> <TO> [OPTIONS]     Execute drag sequence between elements (IDs or selectors)

OPTIONS:
    -h, --help                     Print help information

EXAMPLES:
    # 1. Click an element via selector or ID
    blitz-host mouse click "#test-interaction-button"
    blitz-host mouse click 4294967402

    # 2. Hover over an element
    blitz-host mouse move "#mouse-test-card"
    blitz-host mouse move 4294967464

    # 3. Move to explicit window coordinates
    blitz-host mouse move --x 150 --y 200

    # 4. Press and release mouse button
    blitz-host mouse down "#mouse-test-card"
    blitz-host mouse up "#mouse-test-card"

    # 5. Scroll vertically by 50px
    blitz-host mouse wheel "#test-scroll-container" --dy 50
    blitz-host mouse wheel 4294967473 --dy 50

    # 6. Drag and drop from one element to another
    blitz-host mouse drag "#mouse-test-card" "#test-input"
"##
    );
}

fn print_move_help() {
    println!(
        r##"blitz-host-move: Move mouse / hover pointer over a live Blitz window element or coordinates.

USAGE:
    blitz-host mouse move [TARGET] [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    [TARGET]                 Target element specified by numeric node ID or CSS selector
                             (e.g. 4294967402, "#mouse-test-card"). If provided, cursor moves to element center.
    [DESCRIPTOR_PATH]        Path to host descriptor JSON (auto-discovered if omitted)

OPTIONS:
    --node, -n <NODE_ID>     Target specific node ID
    --selector, -s <SEL>     Target specific element by CSS selector
        --x <X>              Explicit X coordinate in CSS pixels
        --y <Y>              Explicit Y coordinate in CSS pixels
        --pid <PID>          Target specific host process by OS process ID
        --window <ID>        Target specific window ID (optional, defaults to primary window)
    -h, --help               Print help information

NOTE:
    Returns typed ActionResponse JSON on stdout.

EXAMPLES:
    blitz-host mouse move "#mouse-test-card"
    blitz-host mouse move 4294967402
    blitz-host mouse move --x 150 --y 200
    blitz-host mouse move "#mouse-test-card" --pid 37462
"##
    );
}

fn print_down_help() {
    println!(
        r##"blitz-host-down: Press mouse button down on a live Blitz window element or coordinates.

USAGE:
    blitz-host mouse down [TARGET] [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    [TARGET]                 Target element specified by numeric node ID or CSS selector
                             (e.g. 4294967402, "#mouse-test-card")
    [DESCRIPTOR_PATH]        Path to host descriptor JSON (auto-discovered if omitted)

OPTIONS:
    --node, -n <NODE_ID>     Target specific node ID
    --selector, -s <SEL>     Target specific element by CSS selector
        --button <BUTTON>    Mouse button: left, right, middle (default: left)
        --x <X>              Explicit X coordinate in CSS pixels
        --y <Y>              Explicit Y coordinate in CSS pixels
        --pid <PID>          Target specific host process by OS process ID
        --window <ID>        Target specific window ID (optional, defaults to primary window)
    -h, --help               Print help information

NOTE:
    Returns typed ActionResponse JSON on stdout.

EXAMPLES:
    blitz-host mouse down "#mouse-test-card"
    blitz-host mouse down 4294967402 --button right
"##
    );
}

fn print_up_help() {
    println!(
        r##"blitz-host-up: Release mouse button on a live Blitz window element or coordinates.

USAGE:
    blitz-host mouse up [TARGET] [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    [TARGET]                 Target element specified by numeric node ID or CSS selector
                             (e.g. 4294967402, "#mouse-test-card")
    [DESCRIPTOR_PATH]        Path to host descriptor JSON (auto-discovered if omitted)

OPTIONS:
    --node, -n <NODE_ID>     Target specific node ID
    --selector, -s <SEL>     Target specific element by CSS selector
        --button <BUTTON>    Mouse button: left, right, middle (default: left)
        --x <X>              Explicit X coordinate in CSS pixels
        --y <Y>              Explicit Y coordinate in CSS pixels
        --pid <PID>          Target specific host process by OS process ID
        --window <ID>        Target specific window ID (optional, defaults to primary window)
    -h, --help               Print help information

NOTE:
    Returns typed ActionResponse JSON on stdout.

EXAMPLES:
    blitz-host mouse up "#mouse-test-card"
    blitz-host mouse up 4294967402
"##
    );
}

fn print_wheel_help() {
    println!(
        r##"blitz-host-wheel: Dispatch mouse wheel / scroll delta on a live Blitz window element.

USAGE:
    blitz-host mouse wheel [TARGET] [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    [TARGET]                 Target element specified by numeric node ID or CSS selector
                             (optional, scrolls target element or hover target)
    [DESCRIPTOR_PATH]        Path to host descriptor JSON (auto-discovered if omitted)

OPTIONS:
    --node, -n <NODE_ID>     Target specific node ID
    --selector, -s <SEL>     Target specific element by CSS selector
        --dy <DY>            Vertical scroll delta in pixels (e.g. 50, -50)
        --dx <DX>            Horizontal scroll delta in pixels (default: 0)
        --x <X>              Explicit X coordinate in CSS pixels
        --y <Y>              Explicit Y coordinate in CSS pixels
        --pid <PID>          Target specific host process by OS process ID
        --window <ID>        Target specific window ID (optional, defaults to primary window)
    -h, --help               Print help information

NOTE:
    Returns typed ActionResponse JSON on stdout.

EXAMPLES:
    blitz-host mouse wheel "#test-scroll-container" --dy 50
    blitz-host mouse wheel 4294967402 --dy 50
    blitz-host mouse wheel "#test-scroll-container" --dy -30 --pid 37462
"##
    );
}

fn print_drag_help() {
    println!(
        r##"blitz-host-drag: Execute drag sequence between elements (down -> move -> up).

USAGE:
    blitz-host mouse drag <FROM_TARGET> <TO_TARGET> [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    <FROM_TARGET>            Source element specified by numeric node ID or CSS selector
    <TO_TARGET>              Destination element specified by numeric node ID or CSS selector
    [DESCRIPTOR_PATH]        Path to host descriptor JSON (auto-discovered if omitted)

OPTIONS:
        --pid <PID>          Target specific host process by OS process ID
        --window <ID>        Target specific window ID (optional, defaults to primary window)
    -h, --help               Print help information

NOTE:
    Returns typed ActionResponse JSON on stdout.

EXAMPLES:
    blitz-host mouse drag "#mouse-test-card" "#test-input"
    blitz-host mouse drag 4294967402 4294967410
"##
    );
}

fn print_query_help() {
    println!(
        r##"blitz-host-query: Query all matching elements in a live Blitz window DOM.

USAGE:
    blitz-host query <SELECTOR> [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    <SELECTOR>                   CSS selector to evaluate with query_selector_all
    [DESCRIPTOR_PATH]            Path to host descriptor JSON (auto-discovered if omitted)

OPTIONS:
    --scope <TARGET>             Restrict query to descendants of target (node ID or CSS selector)
    --attrs <CSV>                Comma-separated list of HTML attribute names to include
    --exclude-within <SELECTOR>  Exclude matches with a strict ancestor matching this CSS selector
        --pid <PID>              Target specific host process by OS process ID
        --window <ID>            Target specific window ID (optional, defaults to primary window)
    -h, --help                   Print help information

OUTPUT:
    Prints QueryResponse JSON on stdout with matched elements in document order.
"##
    );
}

fn print_resize_help() {
    println!(
        r##"blitz-host-resize: Resize a live Blitz window to logical CSS pixel dimensions.

USAGE:
    blitz-host resize <WIDTH> <HEIGHT> [OPTIONS] [DESCRIPTOR_PATH]

ARGUMENTS:
    <WIDTH>                  Target viewport width in logical CSS pixels (> 0)
    <HEIGHT>                 Target viewport height in logical CSS pixels (> 0)
    [DESCRIPTOR_PATH]        Path to host descriptor JSON (auto-discovered if omitted)

OPTIONS:
        --no-settle          Skip post-resize 2-frame settle wait
        --pid <PID>          Target specific host process by OS process ID
        --window <ID>        Target specific window ID (optional, defaults to primary window)
    -h, --help               Print help information

OUTPUT:
    Automatically settles 2 VSync frames after resizing (unless --no-settle is set).
    Prints typed ResizeResponse JSON on stdout.

EXAMPLES:
    blitz-host resize 390 844
    blitz-host resize 768 1024 --pid 37462
    blitz-host resize 1440 900 --no-settle
"##
    );
}

fn parse_resize_args(subargs: &[String]) -> Result<(u32, u32), String> {
    let mut positional = Vec::new();
    let mut skip_next = false;
    for arg in subargs {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--pid" || arg == "--window" || arg == "--window-id" {
            skip_next = true;
            continue;
        }
        if arg.starts_with("--pid=")
            || arg.starts_with("--window=")
            || arg.starts_with("--window-id=")
            || arg.starts_with('-')
            || is_explicit_descriptor_or_socket(arg)
        {
            continue;
        }
        positional.push(arg.as_str());
    }

    if positional.len() < 2 {
        return Err(
            "'resize' requires <WIDTH> and <HEIGHT> positional arguments (e.g. 'blitz-host resize 390 844')."
                .to_string(),
        );
    }

    let width = positional[0].parse::<u32>().map_err(|_| {
        format!(
            "Invalid <WIDTH> '{}': expected a non-negative integer",
            positional[0]
        )
    })?;
    let height = positional[1].parse::<u32>().map_err(|_| {
        format!(
            "Invalid <HEIGHT> '{}': expected a non-negative integer",
            positional[1]
        )
    })?;

    Ok((width, height))
}

fn parse_no_settle_flag(args: &[String]) -> bool {
    args.iter().any(|a| a == "--no-settle")
}

fn parse_include_attributes_flag(args: &[String]) -> bool {
    args.iter().any(|a| a == "--include-attributes")
}

fn parse_scroll_block_arg(args: &[String]) -> Result<ScrollBlock, String> {
    let mut raw: Option<&str> = None;
    for i in 0..args.len() {
        if args[i] == "--block" && i + 1 < args.len() {
            raw = Some(args[i + 1].as_str());
        } else if let Some(rest) = args[i].strip_prefix("--block=") {
            raw = Some(rest);
        }
    }
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        None | Some("nearest") => Ok(ScrollBlock::Nearest),
        Some("start") => Ok(ScrollBlock::Start),
        Some("center") => Ok(ScrollBlock::Center),
        Some("end") => Ok(ScrollBlock::End),
        Some(other) => Err(format!(
            "Invalid --block value '{other}': expected one of nearest, start, center, end"
        )),
    }
}

fn parse_query_args(subargs: &[String]) -> Result<QueryRequest, String> {
    let mut positional = Vec::new();
    let mut scope: Option<ElementTarget> = None;
    let mut attributes: Vec<String> = Vec::new();
    let mut exclude_within: Option<String> = None;
    let mut skip_next = false;

    for i in 0..subargs.len() {
        let arg = &subargs[i];
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--scope" {
            if i + 1 >= subargs.len() {
                return Err("Option '--scope' requires a value".to_string());
            }
            scope = Some(ElementTarget::from(subargs[i + 1].as_str()));
            skip_next = true;
            continue;
        }
        if let Some(rest) = arg.strip_prefix("--scope=") {
            scope = Some(ElementTarget::from(rest));
            continue;
        }
        if arg == "--attrs" {
            if i + 1 >= subargs.len() {
                return Err("Option '--attrs' requires a comma-separated value".to_string());
            }
            attributes.extend(
                subargs[i + 1]
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string),
            );
            skip_next = true;
            continue;
        }
        if let Some(rest) = arg.strip_prefix("--attrs=") {
            attributes.extend(
                rest.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string),
            );
            continue;
        }
        if arg == "--exclude-within" {
            if i + 1 >= subargs.len() {
                return Err("Option '--exclude-within' requires a CSS selector value".to_string());
            }
            exclude_within = Some(subargs[i + 1].clone());
            skip_next = true;
            continue;
        }
        if let Some(rest) = arg.strip_prefix("--exclude-within=") {
            exclude_within = Some(rest.to_string());
            continue;
        }
        if arg == "--pid" || arg == "--window" || arg == "--window-id" {
            skip_next = true;
            continue;
        }
        if arg.starts_with('-') || is_explicit_descriptor_or_socket(arg) {
            continue;
        }
        positional.push(arg.as_str());
    }

    let Some(selector) = positional.first() else {
        return Err("'query' requires a <SELECTOR> argument.".to_string());
    };

    Ok(QueryRequest {
        window_id: parse_window_arg(subargs),
        selector: (*selector).to_string(),
        scope,
        attributes,
        exclude_within,
    })
}

fn parse_coords_arg(args: &[String]) -> (Option<f32>, Option<f32>) {
    let mut x = None;
    let mut y = None;
    for i in 0..args.len() {
        if args[i] == "--x" && i + 1 < args.len() {
            x = args[i + 1].parse().ok();
        } else if let Some(rest) = args[i].strip_prefix("--x=") {
            x = rest.parse().ok();
        }
        if args[i] == "--y" && i + 1 < args.len() {
            y = args[i + 1].parse().ok();
        } else if let Some(rest) = args[i].strip_prefix("--y=") {
            y = rest.parse().ok();
        }
    }
    (x, y)
}

fn parse_button_arg(args: &[String]) -> Option<String> {
    for i in 0..args.len() {
        if args[i] == "--button" && i + 1 < args.len() {
            return Some(args[i + 1].clone());
        }
        if let Some(rest) = args[i].strip_prefix("--button=") {
            return Some(rest.to_string());
        }
    }
    None
}

fn parse_delta_args(args: &[String]) -> (f64, f64) {
    let mut dx = 0.0f64;
    let mut dy = 0.0f64;
    for i in 0..args.len() {
        if (args[i] == "--dx" || args[i] == "--delta-x") && i + 1 < args.len() {
            dx = args[i + 1].parse().unwrap_or(0.0);
        } else if let Some(rest) = args[i]
            .strip_prefix("--dx=")
            .or_else(|| args[i].strip_prefix("--delta-x="))
        {
            dx = rest.parse().unwrap_or(0.0);
        }
        if (args[i] == "--dy" || args[i] == "--delta-y") && i + 1 < args.len() {
            dy = args[i + 1].parse().unwrap_or(0.0);
        } else if let Some(rest) = args[i]
            .strip_prefix("--dy=")
            .or_else(|| args[i].strip_prefix("--delta-y="))
        {
            dy = rest.parse().unwrap_or(0.0);
        }
    }
    (dx, dy)
}

fn parse_pid_arg(args: &[String]) -> Option<u32> {
    for i in 0..args.len() {
        if args[i] == "--pid" && i + 1 < args.len() {
            return args[i + 1].parse().ok();
        }
        if let Some(rest) = args[i].strip_prefix("--pid=") {
            return rest.parse().ok();
        }
    }
    None
}

fn parse_target_flag(args: &[String]) -> Option<ElementTarget> {
    for i in 0..args.len() {
        if (args[i] == "--selector" || args[i] == "-s" || args[i] == "--node" || args[i] == "-n")
            && i + 1 < args.len()
        {
            return Some(ElementTarget::from(args[i + 1].as_str()));
        }
        if let Some(rest) = args[i]
            .strip_prefix("--selector=")
            .or_else(|| args[i].strip_prefix("-s="))
            .or_else(|| args[i].strip_prefix("--node="))
            .or_else(|| args[i].strip_prefix("-n="))
        {
            return Some(ElementTarget::from(rest));
        }
    }
    None
}

#[allow(dead_code)]
fn parse_node_arg(args: &[String]) -> Option<u64> {
    parse_target_flag(args).and_then(|t| match t {
        ElementTarget::Id(id) => Some(id),
        _ => None,
    })
}

fn parse_window_arg(args: &[String]) -> Option<u64> {
    for i in 0..args.len() {
        if (args[i] == "--window" || args[i] == "--window-id") && i + 1 < args.len() {
            return args[i + 1].parse().ok();
        }
        if let Some(rest) = args[i].strip_prefix("--window=") {
            return rest.parse().ok();
        }
        if let Some(rest) = args[i].strip_prefix("--window-id=") {
            return rest.parse().ok();
        }
    }
    None
}

fn parse_output_arg(args: &[String]) -> Option<PathBuf> {
    for i in 0..args.len() {
        if (args[i] == "-o" || args[i] == "--output") && i + 1 < args.len() {
            return Some(PathBuf::from(&args[i + 1]));
        }
        if let Some(rest) = args[i].strip_prefix("--output=") {
            return Some(PathBuf::from(rest));
        }
        if let Some(rest) = args[i].strip_prefix("-o=") {
            return Some(PathBuf::from(rest));
        }
    }
    None
}

fn is_explicit_descriptor_or_socket(arg: &str) -> bool {
    arg.ends_with(".json") || arg.ends_with(".sock") || arg.starts_with(r"\\.\pipe\")
}

fn determine_selector(args: &[String]) -> TargetSelector {
    if let Some(pid) = parse_pid_arg(args) {
        return TargetSelector::Pid(pid);
    }
    let mut skip_next = false;
    for arg in args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "-o"
            || arg == "--output"
            || arg == "--node"
            || arg == "-n"
            || arg == "--selector"
            || arg == "-s"
            || arg == "--pid"
            || arg == "--window"
            || arg == "--window-id"
            || arg == "--scope"
            || arg == "--attrs"
            || arg == "--exclude-within"
            || arg == "--block"
        {
            skip_next = true;
            continue;
        }
        if arg.starts_with("--output=")
            || arg.starts_with("-o=")
            || arg.starts_with("--node=")
            || arg.starts_with("-n=")
            || arg.starts_with("--selector=")
            || arg.starts_with("-s=")
            || arg.starts_with("--pid=")
            || arg.starts_with("--window=")
            || arg.starts_with("--window-id=")
            || arg.starts_with('-')
        {
            continue;
        }
        if is_explicit_descriptor_or_socket(arg) {
            return TargetSelector::ExplicitPath(PathBuf::from(arg));
        }
    }
    TargetSelector::Auto
}

/// Connect to Blitz host matching the selector, exiting cleanly with code 1 if connection or ambiguity fails.
fn connect_cli_client(selector: &TargetSelector) -> DebugClient {
    match DebugClient::connect_target(selector) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Error connecting to Blitz host: {e}");
            eprintln!("Use 'blitz-host list' to inspect available hosts.");
            std::process::exit(1);
        }
    }
}

/// Helper to parse compound key expressions like `cmd+a`, `command+shift+z`, `shift+tab`.
fn parse_compound_key(raw: &str) -> (String, Option<KeyModifiers>) {
    let mut shift = false;
    let mut ctrl = false;
    let mut alt = false;
    let mut meta = false;
    let mut key_part = raw.trim();

    while let Some(idx) = key_part.find('+') {
        let prefix = key_part[..idx].trim();
        if prefix.eq_ignore_ascii_case("shift") {
            shift = true;
        } else if prefix.eq_ignore_ascii_case("ctrl") || prefix.eq_ignore_ascii_case("control") {
            ctrl = true;
        } else if prefix.eq_ignore_ascii_case("cmd")
            || prefix.eq_ignore_ascii_case("command")
            || prefix.eq_ignore_ascii_case("meta")
            || prefix.eq_ignore_ascii_case("super")
        {
            meta = true;
        } else if prefix.eq_ignore_ascii_case("alt")
            || prefix.eq_ignore_ascii_case("opt")
            || prefix.eq_ignore_ascii_case("option")
        {
            alt = true;
        }
        key_part = key_part[idx + 1..].trim();
    }

    let modifiers = if shift || ctrl || alt || meta {
        Some(KeyModifiers {
            shift,
            ctrl,
            alt,
            meta,
        })
    } else {
        None
    };

    (key_part.to_string(), modifiers)
}

fn handle_move_command(subargs: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if subargs.iter().any(|a| a == "-h" || a == "--help") {
        print_move_help();
        return Ok(());
    }

    let mut positional = Vec::new();
    let mut skip_next = false;
    for arg in subargs {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--pid"
            || arg == "--window"
            || arg == "--window-id"
            || arg == "--x"
            || arg == "--y"
            || arg == "--node"
            || arg == "-n"
            || arg == "--selector"
            || arg == "-s"
        {
            skip_next = true;
            continue;
        }
        if arg.starts_with("--pid=")
            || arg.starts_with("--window=")
            || arg.starts_with("--window-id=")
            || arg.starts_with("--x=")
            || arg.starts_with("--y=")
            || arg.starts_with("--node=")
            || arg.starts_with("-n=")
            || arg.starts_with("--selector=")
            || arg.starts_with("-s=")
            || arg.starts_with('-')
        {
            continue;
        }
        if is_explicit_descriptor_or_socket(arg) {
            continue;
        }
        positional.push(arg.as_str());
    }

    let target =
        parse_target_flag(subargs).or_else(|| positional.first().map(|s| ElementTarget::from(*s)));

    let (cx, cy) = parse_coords_arg(subargs);
    let coords = match (cx, cy) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    };

    if target.is_none() && coords.is_none() {
        eprintln!(
            "Error: 'move' requires either a target <TARGET> (node ID or CSS selector) or coordinates (--x and --y)."
        );
        eprintln!("Run 'blitz-host mouse move --help' for usage.");
        std::process::exit(1);
    }

    let window_id = parse_window_arg(subargs);
    let selector = determine_selector(subargs);

    let mut client = connect_cli_client(&selector);

    eprintln!(
        "Dispatching pointer move (target: {:?}, coords: {:?}) (PID: {})...",
        target,
        coords,
        client.descriptor().pid
    );
    let act_res = client.mouse_move_target(window_id, target, coords, None)?;
    if !parse_no_settle_flag(subargs) {
        let _ = client.settle_window(window_id, 2)?;
    }
    println!("{}", serde_json::to_string_pretty(&act_res)?);
    if !act_res.success {
        if let Some(msg) = &act_res.message {
            eprintln!("Error: {msg}");
        }
        std::process::exit(1);
    }
    Ok(())
}

fn handle_down_command(subargs: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if subargs.iter().any(|a| a == "-h" || a == "--help") {
        print_down_help();
        return Ok(());
    }

    let mut positional = Vec::new();
    let mut skip_next = false;
    for arg in subargs {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--pid"
            || arg == "--window"
            || arg == "--window-id"
            || arg == "--x"
            || arg == "--y"
            || arg == "--button"
            || arg == "--node"
            || arg == "-n"
            || arg == "--selector"
            || arg == "-s"
        {
            skip_next = true;
            continue;
        }
        if arg.starts_with("--pid=")
            || arg.starts_with("--window=")
            || arg.starts_with("--window-id=")
            || arg.starts_with("--x=")
            || arg.starts_with("--y=")
            || arg.starts_with("--button=")
            || arg.starts_with("--node=")
            || arg.starts_with("-n=")
            || arg.starts_with("--selector=")
            || arg.starts_with("-s=")
            || arg.starts_with('-')
        {
            continue;
        }
        if is_explicit_descriptor_or_socket(arg) {
            continue;
        }
        positional.push(arg.as_str());
    }

    let target =
        parse_target_flag(subargs).or_else(|| positional.first().map(|s| ElementTarget::from(*s)));

    let (cx, cy) = parse_coords_arg(subargs);
    let coords = match (cx, cy) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    };
    let button = parse_button_arg(subargs);

    let window_id = parse_window_arg(subargs);
    let selector = determine_selector(subargs);

    let mut client = connect_cli_client(&selector);

    eprintln!(
        "Dispatching pointer down (target: {:?}, coords: {:?}, button: {:?}) (PID: {})...",
        target,
        coords,
        button,
        client.descriptor().pid
    );
    let act_res = client.mouse_down_target(window_id, target, coords, button.as_deref(), None)?;
    if !parse_no_settle_flag(subargs) {
        let _ = client.settle_window(window_id, 2)?;
    }
    println!("{}", serde_json::to_string_pretty(&act_res)?);
    if !act_res.success {
        if let Some(msg) = &act_res.message {
            eprintln!("Error: {msg}");
        }
        std::process::exit(1);
    }
    Ok(())
}

fn handle_up_command(subargs: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if subargs.iter().any(|a| a == "-h" || a == "--help") {
        print_up_help();
        return Ok(());
    }

    let mut positional = Vec::new();
    let mut skip_next = false;
    for arg in subargs {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--pid"
            || arg == "--window"
            || arg == "--window-id"
            || arg == "--x"
            || arg == "--y"
            || arg == "--button"
            || arg == "--node"
            || arg == "-n"
            || arg == "--selector"
            || arg == "-s"
        {
            skip_next = true;
            continue;
        }
        if arg.starts_with("--pid=")
            || arg.starts_with("--window=")
            || arg.starts_with("--window-id=")
            || arg.starts_with("--x=")
            || arg.starts_with("--y=")
            || arg.starts_with("--button=")
            || arg.starts_with("--node=")
            || arg.starts_with("-n=")
            || arg.starts_with("--selector=")
            || arg.starts_with("-s=")
            || arg.starts_with('-')
        {
            continue;
        }
        if is_explicit_descriptor_or_socket(arg) {
            continue;
        }
        positional.push(arg.as_str());
    }

    let target =
        parse_target_flag(subargs).or_else(|| positional.first().map(|s| ElementTarget::from(*s)));

    let (cx, cy) = parse_coords_arg(subargs);
    let coords = match (cx, cy) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    };
    let button = parse_button_arg(subargs);

    let window_id = parse_window_arg(subargs);
    let selector = determine_selector(subargs);

    let mut client = connect_cli_client(&selector);

    eprintln!(
        "Dispatching pointer up (target: {:?}, coords: {:?}, button: {:?}) (PID: {})...",
        target,
        coords,
        button,
        client.descriptor().pid
    );
    let act_res = client.mouse_up_target(window_id, target, coords, button.as_deref(), None)?;
    if !parse_no_settle_flag(subargs) {
        let _ = client.settle_window(window_id, 2)?;
    }
    println!("{}", serde_json::to_string_pretty(&act_res)?);
    if !act_res.success {
        if let Some(msg) = &act_res.message {
            eprintln!("Error: {msg}");
        }
        std::process::exit(1);
    }
    Ok(())
}

fn handle_wheel_command(subargs: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if subargs.iter().any(|a| a == "-h" || a == "--help") {
        print_wheel_help();
        return Ok(());
    }

    let mut positional = Vec::new();
    let mut skip_next = false;
    for arg in subargs {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--pid"
            || arg == "--window"
            || arg == "--window-id"
            || arg == "--x"
            || arg == "--y"
            || arg == "--dx"
            || arg == "--dy"
            || arg == "--delta-x"
            || arg == "--delta-y"
            || arg == "--node"
            || arg == "-n"
            || arg == "--selector"
            || arg == "-s"
        {
            skip_next = true;
            continue;
        }
        if arg.starts_with("--pid=")
            || arg.starts_with("--window=")
            || arg.starts_with("--window-id=")
            || arg.starts_with("--x=")
            || arg.starts_with("--y=")
            || arg.starts_with("--dx=")
            || arg.starts_with("--dy=")
            || arg.starts_with("--delta-x=")
            || arg.starts_with("--delta-y=")
            || arg.starts_with("--node=")
            || arg.starts_with("-n=")
            || arg.starts_with("--selector=")
            || arg.starts_with("-s=")
            || arg.starts_with('-')
        {
            continue;
        }
        if is_explicit_descriptor_or_socket(arg) {
            continue;
        }
        positional.push(arg.as_str());
    }

    let target =
        parse_target_flag(subargs).or_else(|| positional.first().map(|s| ElementTarget::from(*s)));

    let (cx, cy) = parse_coords_arg(subargs);
    let coords = match (cx, cy) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    };
    let (dx, dy) = parse_delta_args(subargs);

    if dy == 0.0 && dx == 0.0 {
        eprintln!(
            "Error: 'wheel' requires a non-zero scroll delta via '--dy <DELTA_Y>' or '--dx <DELTA_X>'."
        );
        eprintln!("Run 'blitz-host mouse wheel --help' for usage.");
        std::process::exit(1);
    }

    let window_id = parse_window_arg(subargs);
    let selector = determine_selector(subargs);

    let mut client = connect_cli_client(&selector);

    eprintln!(
        "Dispatching mouse wheel (target: {:?}, dx: {}, dy: {}, coords: {:?}) (PID: {})...",
        target,
        dx,
        dy,
        coords,
        client.descriptor().pid
    );
    let act_res = client.wheel_target(window_id, target, coords, dx, dy, None)?;
    if !parse_no_settle_flag(subargs) {
        let _ = client.settle_window(window_id, 2)?;
    }
    println!("{}", serde_json::to_string_pretty(&act_res)?);
    if !act_res.success {
        if let Some(msg) = &act_res.message {
            eprintln!("Error: {msg}");
        }
        std::process::exit(1);
    }
    Ok(())
}

fn handle_drag_command(subargs: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if subargs.iter().any(|a| a == "-h" || a == "--help") {
        print_drag_help();
        return Ok(());
    }

    let mut positional = Vec::new();
    let mut skip_next = false;
    for arg in subargs {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--pid" || arg == "--window" || arg == "--window-id" {
            skip_next = true;
            continue;
        }
        if arg.starts_with("--pid=")
            || arg.starts_with("--window=")
            || arg.starts_with("--window-id=")
            || arg.starts_with('-')
        {
            continue;
        }
        if is_explicit_descriptor_or_socket(arg) {
            continue;
        }
        positional.push(arg.as_str());
    }

    if positional.len() < 2 {
        eprintln!(
            "Error: 'drag' requires <FROM_TARGET> and <TO_TARGET> positional arguments (node IDs or CSS selectors)."
        );
        eprintln!("Run 'blitz-host mouse drag --help' for usage.");
        std::process::exit(1);
    }

    let from_target = ElementTarget::from(positional[0]);
    let to_target = ElementTarget::from(positional[1]);

    let window_id = parse_window_arg(subargs);
    let selector = determine_selector(subargs);

    let mut client = connect_cli_client(&selector);

    eprintln!(
        "Dispatching drag sequence from target '{}' to target '{}' (PID: {})...",
        from_target,
        to_target,
        client.descriptor().pid
    );
    let act_res = client.drag_target(from_target, to_target)?;
    if !parse_no_settle_flag(subargs) {
        let _ = client.settle_window(window_id, 2)?;
    }
    println!("{}", serde_json::to_string_pretty(&act_res)?);
    if !act_res.success {
        if let Some(msg) = &act_res.message {
            eprintln!("Error: {msg}");
        }
        std::process::exit(1);
    }
    Ok(())
}

fn handle_click_command(subargs: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if subargs.iter().any(|a| a == "-h" || a == "--help") {
        print_click_help();
        return Ok(());
    }

    let mut positional = Vec::new();
    let mut skip_next = false;
    for arg in subargs {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--pid"
            || arg == "--window"
            || arg == "--window-id"
            || arg == "--node"
            || arg == "-n"
            || arg == "--selector"
            || arg == "-s"
        {
            skip_next = true;
            continue;
        }
        if arg.starts_with("--pid=")
            || arg.starts_with("--window=")
            || arg.starts_with("--window-id=")
            || arg.starts_with("--node=")
            || arg.starts_with("-n=")
            || arg.starts_with("--selector=")
            || arg.starts_with("-s=")
            || arg.starts_with('-')
        {
            continue;
        }
        if is_explicit_descriptor_or_socket(arg) {
            continue;
        }
        positional.push(arg.as_str());
    }

    let target =
        parse_target_flag(subargs).or_else(|| positional.first().map(|s| ElementTarget::from(*s)));

    let target = match target {
        Some(t) => t,
        None => {
            eprintln!(
                "Error: 'click' requires a target <TARGET> argument (node ID or CSS selector)."
            );
            eprintln!("Run 'blitz-host mouse click --help' for usage.");
            std::process::exit(1);
        }
    };

    let window_id = parse_window_arg(subargs);
    let selector = determine_selector(subargs);

    let mut client = connect_cli_client(&selector);

    eprintln!(
        "Dispatching click action to target '{}' (PID: {})...",
        target,
        client.descriptor().pid
    );
    let act_res = client.click_target_window(window_id, target)?;
    if !parse_no_settle_flag(subargs) {
        let _settle_res = client.settle_window(window_id, 2)?;
    }
    println!("{}", serde_json::to_string_pretty(&act_res)?);
    if !act_res.success {
        if let Some(msg) = &act_res.message {
            eprintln!("Error: {msg}");
        }
        std::process::exit(1);
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();

    // If run with no arguments or top-level -h/--help:
    if args.len() <= 1 || (args.len() == 2 && (args[1] == "-h" || args[1] == "--help")) {
        print_main_help();
        return Ok(());
    }

    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("blitz-host {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let subcmd = args[1].as_str();

    match subcmd {
        "list" => {
            let subargs = &args[2..];
            if subargs.iter().any(|a| a == "-h" || a == "--help") {
                print_list_help();
                return Ok(());
            }

            let hosts = blitz_host::transport::list_hosts()?;
            println!("{}", serde_json::to_string_pretty(&hosts)?);
            Ok(())
        }
        "inspect" => {
            let subargs = &args[2..];
            if subargs.iter().any(|a| a == "-h" || a == "--help") {
                print_inspect_help();
                return Ok(());
            }

            let output_path = parse_output_arg(subargs);
            let window_id = parse_window_arg(subargs);
            let selector = determine_selector(subargs);

            // Extract optional target from `--node <ID>` / `-n <ID>` / `--selector <SEL>` / `-s <SEL>` or positional argument
            let mut positional = Vec::new();
            let mut skip_next = false;
            for arg in subargs {
                if skip_next {
                    skip_next = false;
                    continue;
                }
                if arg == "-o"
                    || arg == "--output"
                    || arg == "--node"
                    || arg == "-n"
                    || arg == "--selector"
                    || arg == "-s"
                    || arg == "--pid"
                    || arg == "--window"
                    || arg == "--window-id"
                {
                    skip_next = true;
                    continue;
                }
                if arg.starts_with("--output=")
                    || arg.starts_with("-o=")
                    || arg.starts_with("--node=")
                    || arg.starts_with("-n=")
                    || arg.starts_with("--selector=")
                    || arg.starts_with("-s=")
                    || arg.starts_with("--pid=")
                    || arg.starts_with("--window=")
                    || arg.starts_with("--window-id=")
                    || arg.starts_with('-')
                    || is_explicit_descriptor_or_socket(arg)
                {
                    continue;
                }
                positional.push(arg.as_str());
            }

            let target = parse_target_flag(subargs)
                .or_else(|| positional.first().map(|s| ElementTarget::from(*s)));

            let mut client = connect_cli_client(&selector);

            let mut req = InspectRequest {
                window_id,
                include_attributes: parse_include_attributes_flag(subargs),
                ..Default::default()
            };
            if let Some(t) = target {
                match t {
                    ElementTarget::Id(id) => req.root_node_id = Some(id),
                    ElementTarget::Selector(sel) => req.selector = Some(sel),
                }
            }
            let response = client.inspect(req)?;

            if let Some(target_file) = output_path {
                let json_str = serde_json::to_string_pretty(&response)?;
                let bytes = json_str.len();
                if let Some(parent) = target_file.parent()
                    && !parent.as_os_str().is_empty()
                {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::write(&target_file, &json_str).map_err(|e| {
                    std::io::Error::new(
                        e.kind(),
                        format!(
                            "Failed to write inspection output to {}: {e}",
                            target_file.display()
                        ),
                    )
                })?;

                let abs_path = std::fs::canonicalize(&target_file).unwrap_or(target_file);
                let metadata = serde_json::json!({
                    "success": true,
                    "filePath": abs_path.to_string_lossy(),
                    "rootId": response.root_id,
                    "nodeCount": response.node_count,
                    "bytes": bytes,
                    "message": format!(
                        "Saved DOM inspection snapshot ({} nodes) to {}",
                        response.node_count,
                        abs_path.display()
                    )
                });
                println!("{}", serde_json::to_string_pretty(&metadata)?);
            } else {
                println!("{}", serde_json::to_string_pretty(&response)?);
            }

            if response.node_count == 0 && response.message.is_some() {
                if let Some(msg) = &response.message {
                    eprintln!("Error: {msg}");
                }
                std::process::exit(1);
            }
            Ok(())
        }
        "query" => {
            let subargs = &args[2..];
            if subargs.iter().any(|a| a == "-h" || a == "--help") {
                print_query_help();
                return Ok(());
            }

            let req = match parse_query_args(subargs) {
                Ok(r) => r,
                Err(err) => {
                    eprintln!("Error: {err}");
                    eprintln!("Run 'blitz-host query --help' for usage.");
                    std::process::exit(1);
                }
            };

            let selector = determine_selector(subargs);
            let mut client = connect_cli_client(&selector);
            let response = client.query(req)?;
            println!("{}", serde_json::to_string_pretty(&response)?);
            if response.matches.is_empty() && response.message.is_some() {
                if let Some(msg) = &response.message {
                    eprintln!("Error: {msg}");
                }
                std::process::exit(1);
            }
            Ok(())
        }
        "capture" => {
            let subargs = &args[2..];
            if subargs.iter().any(|a| a == "-h" || a == "--help") {
                print_capture_help();
                return Ok(());
            }

            let output_path = parse_output_arg(subargs);
            let target_file = match output_path {
                Some(p) => p,
                None => {
                    eprintln!(
                        "Error: Output path is required. Use '-o <PATH>' or '--output <PATH>' to specify where to save the screenshot."
                    );
                    eprintln!("Run 'blitz-host capture --help' for usage.");
                    std::process::exit(1);
                }
            };

            let window_id = parse_window_arg(subargs);
            let selector = determine_selector(subargs);

            // Extract optional target from `--node` / `-n` / `--selector` / `-s` or positional argument
            let mut positional = Vec::new();
            let mut skip_next = false;
            for arg in subargs {
                if skip_next {
                    skip_next = false;
                    continue;
                }
                if arg == "-o"
                    || arg == "--output"
                    || arg == "--node"
                    || arg == "-n"
                    || arg == "--selector"
                    || arg == "-s"
                    || arg == "--pid"
                    || arg == "--window"
                    || arg == "--window-id"
                {
                    skip_next = true;
                    continue;
                }
                if arg.starts_with('-') || is_explicit_descriptor_or_socket(arg) {
                    continue;
                }
                positional.push(arg.as_str());
            }

            let target = parse_target_flag(subargs)
                .or_else(|| positional.first().map(|s| ElementTarget::from(*s)));

            let mut client = connect_cli_client(&selector);

            let resp = match target {
                Some(t) => client.capture_target_window(window_id, t, &target_file),
                None => client.capture_window(window_id, &target_file),
            };

            let resp = match resp {
                Ok(r) => r,
                Err(err) => {
                    eprintln!("Error capturing visual screenshot: {err}");
                    std::process::exit(1);
                }
            };

            if !resp.success {
                eprintln!(
                    "Capture failed: {}",
                    resp.message.as_deref().unwrap_or("unknown error")
                );
                std::process::exit(1);
            }

            println!("{}", serde_json::to_string_pretty(&resp)?);
            Ok(())
        }
        "resize" => {
            let subargs = &args[2..];
            if subargs.iter().any(|a| a == "-h" || a == "--help") {
                print_resize_help();
                return Ok(());
            }

            let (width, height) = match parse_resize_args(subargs) {
                Ok(dims) => dims,
                Err(err) => {
                    eprintln!("Error: {err}");
                    eprintln!("Run 'blitz-host resize --help' for usage.");
                    std::process::exit(1);
                }
            };

            let window_id = parse_window_arg(subargs);
            let selector = determine_selector(subargs);
            let mut client = connect_cli_client(&selector);

            eprintln!(
                "Resizing window to {width}x{height} logical px (PID: {})...",
                client.descriptor().pid
            );
            let resp = client.resize_window(window_id, width, height)?;
            if resp.success && !parse_no_settle_flag(subargs) {
                let _settle_res = client.settle_window(window_id, 2)?;
            }
            println!("{}", serde_json::to_string_pretty(&resp)?);
            if !resp.success {
                if let Some(msg) = &resp.message {
                    eprintln!("Error: {msg}");
                }
                std::process::exit(1);
            }
            Ok(())
        }
        "focus" => {
            let subargs = &args[2..];
            if subargs.iter().any(|a| a == "-h" || a == "--help") {
                print_focus_help();
                return Ok(());
            }

            let mut positional = Vec::new();
            let mut focus_visible_opt: Option<bool> = None;
            let mut skip_next = false;
            for i in 0..subargs.len() {
                let arg = &subargs[i];
                if skip_next {
                    skip_next = false;
                    continue;
                }
                if arg == "--focus-visible" {
                    if let Some(next) = subargs.get(i + 1)
                        && (next.eq_ignore_ascii_case("true") || next.eq_ignore_ascii_case("false"))
                    {
                        focus_visible_opt = next.parse::<bool>().ok();
                        skip_next = true;
                    } else {
                        focus_visible_opt = Some(true);
                    }
                    continue;
                }
                if arg == "--no-focus-visible" {
                    focus_visible_opt = Some(false);
                    continue;
                }
                if let Some(rest) = arg.strip_prefix("--focus-visible=") {
                    focus_visible_opt = rest.parse::<bool>().ok();
                    continue;
                }
                if arg == "--pid"
                    || arg == "--window"
                    || arg == "--window-id"
                    || arg == "--node"
                    || arg == "-n"
                    || arg == "--selector"
                    || arg == "-s"
                {
                    skip_next = true;
                    continue;
                }
                if arg.starts_with("--pid=")
                    || arg.starts_with("--window=")
                    || arg.starts_with("--window-id=")
                    || arg.starts_with("--node=")
                    || arg.starts_with("-n=")
                    || arg.starts_with("--selector=")
                    || arg.starts_with("-s=")
                    || arg.starts_with('-')
                {
                    continue;
                }
                if is_explicit_descriptor_or_socket(arg) {
                    continue;
                }
                positional.push(arg.as_str());
            }

            let target = parse_target_flag(subargs)
                .or_else(|| positional.first().map(|s| ElementTarget::from(*s)));

            let target = match target {
                Some(t) => t,
                None => {
                    eprintln!(
                        "Error: 'focus' requires a target <TARGET> argument (node ID or CSS selector)."
                    );
                    eprintln!("Run 'blitz-host focus --help' for usage.");
                    std::process::exit(1);
                }
            };

            let window_id = parse_window_arg(subargs);
            let selector = determine_selector(subargs);

            let mut client = connect_cli_client(&selector);

            eprintln!(
                "Dispatching focus action to target '{}' (PID: {})...",
                target,
                client.descriptor().pid
            );
            let act_res = client.focus_target_with_options(window_id, target, focus_visible_opt)?;
            let _settle_res = client.settle_window(window_id, 2)?;
            println!("{}", serde_json::to_string_pretty(&act_res)?);
            if !act_res.success {
                if let Some(msg) = &act_res.message {
                    eprintln!("Error: {msg}");
                }
                std::process::exit(1);
            }
            Ok(())
        }
        "scroll-into-view" => {
            let subargs = &args[2..];
            if subargs.iter().any(|a| a == "-h" || a == "--help") {
                print_scroll_into_view_help();
                return Ok(());
            }

            let mut positional = Vec::new();
            let mut skip_next = false;
            for arg in subargs {
                if skip_next {
                    skip_next = false;
                    continue;
                }
                if arg == "--pid"
                    || arg == "--window"
                    || arg == "--window-id"
                    || arg == "--node"
                    || arg == "-n"
                    || arg == "--selector"
                    || arg == "-s"
                    || arg == "--block"
                {
                    skip_next = true;
                    continue;
                }
                if arg.starts_with('-') || is_explicit_descriptor_or_socket(arg) {
                    continue;
                }
                positional.push(arg.as_str());
            }

            let block = match parse_scroll_block_arg(subargs) {
                Ok(b) => b,
                Err(err) => {
                    eprintln!("Error: {err}");
                    eprintln!("Run 'blitz-host scroll-into-view --help' for usage.");
                    std::process::exit(1);
                }
            };

            let target = parse_target_flag(subargs)
                .or_else(|| positional.first().map(|s| ElementTarget::from(*s)));
            let Some(target) = target else {
                eprintln!(
                    "Error: 'scroll-into-view' requires a target <TARGET> argument (node ID or CSS selector)."
                );
                eprintln!("Run 'blitz-host scroll-into-view --help' for usage.");
                std::process::exit(1);
            };

            let window_id = parse_window_arg(subargs);
            let selector = determine_selector(subargs);
            let mut client = connect_cli_client(&selector);

            eprintln!(
                "Dispatching scroll-into-view action to target '{}' (block: {:?}) (PID: {})...",
                target,
                block,
                client.descriptor().pid
            );
            let act_res = client.scroll_into_view_with_block(window_id, target, block)?;
            let _settle_res = client.settle_window(window_id, 2)?;
            println!("{}", serde_json::to_string_pretty(&act_res)?);
            if !act_res.success {
                if let Some(msg) = &act_res.message {
                    eprintln!("Error: {msg}");
                }
                std::process::exit(1);
            }
            Ok(())
        }
        "set-value" => {
            let subargs = &args[2..];
            if subargs.iter().any(|a| a == "-h" || a == "--help") {
                print_set_value_help();
                return Ok(());
            }

            // Extract positional non-flag arguments
            let mut positional = Vec::new();
            let mut skip_next = false;
            for arg in subargs {
                if skip_next {
                    skip_next = false;
                    continue;
                }
                if arg == "--pid"
                    || arg == "--window"
                    || arg == "--window-id"
                    || arg == "--node"
                    || arg == "-n"
                    || arg == "--selector"
                    || arg == "-s"
                {
                    skip_next = true;
                    continue;
                }
                if arg.starts_with("--pid=")
                    || arg.starts_with("--window=")
                    || arg.starts_with("--window-id=")
                    || arg.starts_with("--node=")
                    || arg.starts_with("-n=")
                    || arg.starts_with("--selector=")
                    || arg.starts_with("-s=")
                    || arg.starts_with('-')
                {
                    continue;
                }
                if is_explicit_descriptor_or_socket(arg) {
                    continue;
                }
                positional.push(arg.as_str());
            }

            let flag_target = parse_target_flag(subargs);
            let (target, value) = match flag_target {
                Some(t) => {
                    let val = positional.first().copied().unwrap_or("").to_string();
                    (t, val)
                }
                None => {
                    if positional.is_empty() {
                        eprintln!(
                            "Error: 'set-value' requires target <TARGET> and <VALUE> arguments (e.g. '#test-input' 'hello')."
                        );
                        eprintln!("Run 'blitz-host set-value --help' for usage.");
                        std::process::exit(1);
                    }
                    let t = ElementTarget::from(positional[0]);
                    let val = if positional.len() > 1 {
                        positional[1].to_string()
                    } else {
                        String::new()
                    };
                    (t, val)
                }
            };

            let window_id = parse_window_arg(subargs);
            let selector = determine_selector(subargs);

            let mut client = connect_cli_client(&selector);

            eprintln!(
                "Dispatching set-value action (value: {:?}) to target '{}' (PID: {})...",
                value,
                target,
                client.descriptor().pid
            );
            let act_res = client.set_value_target_window(window_id, target, value)?;
            let _settle_res = client.settle_window(window_id, 2)?;
            println!("{}", serde_json::to_string_pretty(&act_res)?);
            if !act_res.success {
                if let Some(msg) = &act_res.message {
                    eprintln!("Error: {msg}");
                }
                std::process::exit(1);
            }
            Ok(())
        }
        "key" => {
            let subargs = &args[2..];
            if subargs.iter().any(|a| a == "-h" || a == "--help") {
                print_key_help();
                return Ok(());
            }

            // Extract positional non-flag arguments
            let mut positional = Vec::new();
            let mut skip_next = false;
            for arg in subargs {
                if skip_next {
                    skip_next = false;
                    continue;
                }
                if arg == "--pid"
                    || arg == "--window"
                    || arg == "--window-id"
                    || arg == "--node"
                    || arg == "-n"
                    || arg == "--selector"
                    || arg == "-s"
                {
                    skip_next = true;
                    continue;
                }
                if arg.starts_with("--pid=")
                    || arg.starts_with("--window=")
                    || arg.starts_with("--window-id=")
                    || arg.starts_with("--node=")
                    || arg.starts_with("-n=")
                    || arg.starts_with("--selector=")
                    || arg.starts_with("-s=")
                    || arg.starts_with('-')
                {
                    continue;
                }
                if is_explicit_descriptor_or_socket(arg) {
                    continue;
                }
                positional.push(arg.as_str());
            }

            if positional.is_empty() {
                eprintln!(
                    "Error: 'key' requires a <KEY_SPEC> argument (e.g. cmd+a, shift+tab, enter, escape)."
                );
                eprintln!("Run 'blitz-host key --help' for usage.");
                std::process::exit(1);
            }

            let raw_key_str = positional[0];
            let (key_str, modifiers) = parse_compound_key(raw_key_str);
            let target = parse_target_flag(subargs);
            let window_id = parse_window_arg(subargs);
            let selector = determine_selector(subargs);

            let mut client = connect_cli_client(&selector);

            eprintln!(
                "Dispatching key action '{key_str}' (target: {:?}, modifiers: {:?}) (PID: {})...",
                target,
                modifiers,
                client.descriptor().pid
            );
            let act_res = client.key_target(window_id, target, &key_str, modifiers)?;
            if !parse_no_settle_flag(subargs) {
                let _settle_res = client.settle_window(window_id, 2)?;
            }
            println!("{}", serde_json::to_string_pretty(&act_res)?);
            if !act_res.success {
                if let Some(msg) = &act_res.message {
                    eprintln!("Error: {msg}");
                }
                std::process::exit(1);
            }
            Ok(())
        }
        "mouse" => {
            let subargs = &args[2..];
            if subargs.is_empty() || subargs.iter().any(|a| a == "-h" || a == "--help") {
                print_mouse_namespace_help();
                return Ok(());
            }

            let mouse_subcmd = subargs[0].as_str();
            let mouse_subargs = &subargs[1..];
            match mouse_subcmd {
                "click" => handle_click_command(mouse_subargs)?,
                "move" => handle_move_command(mouse_subargs)?,
                "down" => handle_down_command(mouse_subargs)?,
                "up" => handle_up_command(mouse_subargs)?,
                "wheel" => handle_wheel_command(mouse_subargs)?,
                "drag" => handle_drag_command(mouse_subargs)?,
                "-h" | "--help" => {
                    print_mouse_namespace_help();
                    return Ok(());
                }
                other => {
                    eprintln!(
                        "Unknown mouse subcommand: '{other}'. Use 'blitz-host mouse --help' for available subcommands."
                    );
                    std::process::exit(1);
                }
            }
            Ok(())
        }
        "click" | "move" | "down" | "up" | "wheel" | "drag" => {
            eprintln!(
                "Error: '{subcmd}' is a pointer command and belongs under the 'mouse' namespace. Run 'blitz-host mouse {subcmd} ...' instead."
            );
            std::process::exit(1);
        }
        other => {
            eprintln!(
                "Unknown subcommand: '{other}'. Use 'blitz-host --help' for available subcommands."
            );
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn test_parse_query_args_full_and_defaults() {
        let req = parse_query_args(&s(&[
            "h2, [data-slot='preview']",
            "--scope",
            "#main",
            "--attrs",
            "data-slot, data-lens-component",
            "--exclude-within",
            "[data-slot='preview']",
            "--pid",
            "1234",
            "--window",
            "9",
        ]))
        .expect("query args must parse");

        assert_eq!(req.selector, "h2, [data-slot='preview']");
        assert_eq!(req.scope, Some(ElementTarget::Selector("#main".to_string())));
        assert_eq!(
            req.attributes,
            vec!["data-slot".to_string(), "data-lens-component".to_string()]
        );
        assert_eq!(
            req.exclude_within.as_deref(),
            Some("[data-slot='preview']")
        );
        assert_eq!(req.window_id, Some(9));

        let minimal = parse_query_args(&s(&["button"])).expect("minimal query must parse");
        assert_eq!(minimal.selector, "button");
        assert!(minimal.scope.is_none());
        assert!(minimal.attributes.is_empty());
        assert!(minimal.exclude_within.is_none());
    }

    #[test]
    fn test_parse_scroll_block_arg() {
        assert_eq!(
            parse_scroll_block_arg(&s(&["#target"])).unwrap(),
            ScrollBlock::Nearest
        );
        assert_eq!(
            parse_scroll_block_arg(&s(&["#target", "--block", "center"])).unwrap(),
            ScrollBlock::Center
        );
        assert_eq!(
            parse_scroll_block_arg(&s(&["#target", "--block=start"])).unwrap(),
            ScrollBlock::Start
        );
        assert_eq!(
            parse_scroll_block_arg(&s(&["#target", "--block", "end"])).unwrap(),
            ScrollBlock::End
        );
        assert!(parse_scroll_block_arg(&s(&["#target", "--block", "invalid"])).is_err());
    }

    #[test]
    fn test_parse_include_attributes_and_no_settle_flags() {
        assert!(!parse_include_attributes_flag(&s(&["#root"])));
        assert!(parse_include_attributes_flag(&s(&[
            "#root",
            "--include-attributes"
        ])));

        assert!(!parse_no_settle_flag(&s(&["#btn"])));
        assert!(parse_no_settle_flag(&s(&["#btn", "--no-settle"])));
        assert!(parse_no_settle_flag(&s(&["Enter", "--no-settle"])));
    }

    #[test]
    fn test_parse_resize_args() {
        assert_eq!(parse_resize_args(&s(&["390", "844"])).unwrap(), (390, 844));
        assert_eq!(
            parse_resize_args(&s(&[
                "768",
                "1024",
                "--pid",
                "4321",
                "--window",
                "9",
                "--no-settle"
            ]))
            .unwrap(),
            (768, 1024)
        );
        assert_eq!(
            parse_resize_args(&s(&["--pid=4321", "1440", "900", "/tmp/host.json"])).unwrap(),
            (1440, 900)
        );
        assert!(parse_resize_args(&s(&["390"])).is_err());
        assert!(parse_resize_args(&s(&["abc", "844"])).is_err());
        assert!(parse_resize_args(&s(&["390", "-10"])).is_err());
    }
}
