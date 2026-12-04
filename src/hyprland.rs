//! Small Hyprland IPC integration for the detached call window.

use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::process::Command;
use std::time::Duration;

const POP_OUT_TITLE_SUFFIX: &str = " — ZapFast Plus";
const RULE_NAME: &str = "zapfast-call-popout-floating";

/// Prepares Hyprland to float the next detached call window.
///
/// Current Hyprland releases accept runtime Lua window rules. Older releases
/// fall back to watching the open-window event and floating the matching
/// window by address.
pub(crate) fn prepare_call_popout() {
    let Some(class) = app_class() else {
        return;
    };

    let _ = register_runtime_rule(&class);

    // Reassert the floating state on the matching open-window event in case
    // the runtime rule API or its class match is unavailable.
    watch_for_call_popout();
}

fn app_class() -> Option<String> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
    if !crate::app::hyprland(
        std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some(),
        desktop.as_deref(),
    ) {
        return None;
    }

    Some(fastframe_desktop::desktop_entry("zapfast"))
}

fn register_runtime_rule(class: &str) -> bool {
    let class_pattern = format!("^{}$", regex_literal(class));
    let Some(class_literal) = lua_string_literal(&class_pattern) else {
        return false;
    };
    let Some(title_literal) = lua_string_literal(&format!(".*{POP_OUT_TITLE_SUFFIX}$")) else {
        return false;
    };
    let code = format!(
        "hl.window_rule({{ name = \"{RULE_NAME}\", match = {{ class = {class_literal}, initial_title = {title_literal} }}, float = true }})"
    );
    let Ok(output) = Command::new("hyprctl").args(["eval", &code]).output() else {
        return false;
    };

    output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "ok"
}

fn regex_literal(value: &str) -> String {
    let mut literal = String::with_capacity(value.len());
    for character in value.chars() {
        if matches!(
            character,
            '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '^' | '$' | '|'
        ) {
            literal.push('\\');
        }
        literal.push(character);
    }
    literal
}

fn lua_string_literal(value: &str) -> Option<String> {
    if value.chars().any(char::is_control) {
        return None;
    }

    let mut literal = String::with_capacity(value.len() + 2);
    literal.push('"');
    for character in value.chars() {
        if matches!(character, '\\' | '"') {
            literal.push('\\');
        }
        literal.push(character);
    }
    literal.push('"');
    Some(literal)
}

fn watch_for_call_popout() {
    let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") else {
        return;
    };
    let Ok(signature) = std::env::var("HYPRLAND_INSTANCE_SIGNATURE") else {
        return;
    };
    let socket_path = std::path::PathBuf::from(runtime)
        .join("hypr")
        .join(signature)
        .join(".socket2.sock");
    let Ok(stream) = UnixStream::connect(socket_path) else {
        return;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));

    let _ = std::thread::Builder::new()
        .name("zapfast-hyprland-call-popout".to_owned())
        .spawn(move || {
            let reader = BufReader::new(stream);
            for event in reader.lines() {
                let Ok(event) = event else {
                    break;
                };
                let Some(payload) = event.strip_prefix("openwindow>>") else {
                    continue;
                };
                let mut fields = payload.splitn(4, ',');
                let Some(address) = fields.next() else {
                    continue;
                };
                let _workspace = fields.next();
                let _window_class = fields.next();
                let Some(title) = fields.next() else {
                    continue;
                };
                if !title.ends_with(POP_OUT_TITLE_SUFFIX) {
                    continue;
                }
                let Some(hex_address) = address.strip_prefix("0x") else {
                    continue;
                };
                if hex_address.is_empty() || !hex_address.chars().all(|c| c.is_ascii_hexdigit()) {
                    continue;
                }

                if !dispatch_window("setfloating", &format!("address:{address}")) {
                    log::debug!("[CALL] Hyprland did not float the pop-out window");
                }
                break;
            }
        });
}

fn dispatch_window(dispatcher: &str, args: &str) -> bool {
    Command::new("hyprctl")
        .args(["dispatch", dispatcher, args])
        .output()
        .is_ok_and(|output| {
            output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "ok"
        })
}
