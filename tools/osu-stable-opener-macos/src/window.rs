//! Window observation and client readiness classification.
//!
//! Native window metadata is collected by a tiny Swift helper
//! (`src/window_probe.swift`) using CoreGraphics and AppKit. Readiness
//! is classified strictly: a stale updater window is never considered a
//! successfully launched client.

use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

const WINDOW_PROBE_SOURCE: &str = include_str!("window_probe.swift");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WindowInfo {
    pub window_id: i64,
    pub pid: u32,
    pub owner: String,
    pub title: String,
    pub layer: i32,
    pub onscreen: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WindowProbeOutput {
    pub frontmost_pid: u32,
    pub frontmost_app: String,
    pub windows: Vec<WindowInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowClass {
    Updater,
    Loading,
    MainMenu,
    UnsupportedOsModal,
    Other,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientWindowState {
    pub updater: Vec<String>,
    pub loading: Vec<String>,
    pub main_menu: Vec<String>,
    pub modal: Vec<String>,
    pub other: Vec<String>,
    pub client_focused: bool,
}

impl ClientWindowState {
    pub fn ready(&self) -> bool {
        !self.main_menu.is_empty()
            && self.updater.is_empty()
            && self.loading.is_empty()
            && self.modal.is_empty()
    }
    pub fn modal_blocking(&self) -> bool {
        !self.modal.is_empty()
    }
    pub fn updater_only(&self) -> bool {
        !self.updater.is_empty() && self.main_menu.is_empty()
    }
    pub fn loading_only(&self) -> bool {
        self.main_menu.is_empty() && (self.loading.len() + self.updater.len()) > 0
    }
    pub fn phase(&self) -> &'static str {
        if self.modal_blocking() {
            "modal_blocked"
        } else if self.ready() {
            "main_menu"
        } else if self.updater_only() {
            "updater"
        } else if !self.loading.is_empty() {
            "loading"
        } else if !self.main_menu.is_empty() {
            "main_menu_with_stale_windows"
        } else if self.updater.is_empty() && self.loading.is_empty() {
            "starting"
        } else {
            "unknown"
        }
    }
}

/// Classify a window title as emitted by osu!stable / Wine.
pub fn classify_title(title: &str) -> WindowClass {
    let t = title.trim().to_ascii_lowercase();
    if t.is_empty() {
        return WindowClass::Other;
    }
    if t.contains("updater") {
        WindowClass::Updater
    } else if t.contains("unsupported operating system") {
        WindowClass::UnsupportedOsModal
    } else if t.contains("(loading)") || t.starts_with("osu! loading") {
        WindowClass::Loading
    } else if t == "osu!" {
        WindowClass::MainMenu
    } else {
        WindowClass::Other
    }
}

/// Filter and classify windows belonging to the managed processes.
pub fn classify_client_windows(
    output: &WindowProbeOutput,
    managed_pids: &[u32],
) -> ClientWindowState {
    let mut state = ClientWindowState::default();
    for w in &output.windows {
        if !managed_pids.contains(&w.pid) {
            continue;
        }
        match classify_title(&w.title) {
            WindowClass::Updater => state.updater.push(w.title.clone()),
            WindowClass::Loading => state.loading.push(w.title.clone()),
            WindowClass::MainMenu => state.main_menu.push(w.title.clone()),
            WindowClass::UnsupportedOsModal => state.modal.push(w.title.clone()),
            WindowClass::Other => {
                if !w.title.trim().is_empty() {
                    state.other.push(w.title.clone());
                }
            }
        }
    }
    state.client_focused = managed_pids.contains(&output.frontmost_pid);
    state
}

/// Ensure the compiled window probe helper exists, compiling it from
/// the embedded Swift source when needed.
pub fn ensure_window_probe(root: &Path) -> Result<std::path::PathBuf, String> {
    let tools_dir = root.join("tools");
    let binary = tools_dir.join("windowprobe");
    let source = tools_dir.join("window_probe.swift");
    std::fs::create_dir_all(&tools_dir).map_err(|e| e.to_string())?;
    let needs_compile = !binary.is_file()
        || std::fs::metadata(&source)
            .map(|m| m.len() as usize != WINDOW_PROBE_SOURCE.len())
            .unwrap_or(true);
    if needs_compile {
        std::fs::write(&source, WINDOW_PROBE_SOURCE).map_err(|e| e.to_string())?;
        let tmp = tools_dir.join("windowprobe.tmp");
        let status = Command::new("swiftc")
            .args(["-O", "-o"])
            .arg(&tmp)
            .arg(&source)
            .status()
            .map_err(|e| format!("failed to run swiftc (Xcode CLT required): {e}"))?;
        if !status.success() {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("swiftc failed to compile window probe ({status})"));
        }
        std::fs::rename(&tmp, &binary).map_err(|e| e.to_string())?;
    }
    Ok(binary)
}

/// Query window metadata from the native helper.
pub fn probe_windows(root: &Path) -> Result<WindowProbeOutput, String> {
    let binary = ensure_window_probe(root)?;
    let out = Command::new(&binary)
        .output()
        .map_err(|e| format!("window probe failed to run: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "window probe exited {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("invalid window probe JSON: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(pid: u32, title: &str) -> WindowInfo {
        WindowInfo {
            window_id: 1,
            pid,
            owner: "wine".into(),
            title: title.into(),
            layer: 0,
            onscreen: true,
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
        }
    }

    fn output(front: u32, windows: Vec<WindowInfo>) -> WindowProbeOutput {
        WindowProbeOutput {
            frontmost_pid: front,
            frontmost_app: "wine".into(),
            windows,
        }
    }

    #[test]
    fn classifies_titles_strictly() {
        assert_eq!(classify_title("osu!"), WindowClass::MainMenu);
        assert_eq!(classify_title("osu! updater"), WindowClass::Updater);
        assert_eq!(classify_title("osu! (loading)"), WindowClass::Loading);
        assert_eq!(
            classify_title("Unsupported operating system"),
            WindowClass::UnsupportedOsModal
        );
        assert_eq!(classify_title("Terminal"), WindowClass::Other);
        assert_eq!(classify_title(""), WindowClass::Other);
    }

    #[test]
    fn modal_blocks_readiness_even_if_main_window_exists() {
        let blocked = classify_client_windows(
            &output(
                42,
                vec![
                    win(42, "osu!"),
                    win(42, "Unsupported operating system"),
                    win(42, "osu! (loading)"),
                ],
            ),
            &[42],
        );
        assert!(blocked.modal_blocking());
        assert!(!blocked.ready());
        assert_eq!(blocked.phase(), "modal_blocked");
        let dismissed = classify_client_windows(&output(42, vec![win(42, "osu!")]), &[42]);
        assert!(!dismissed.modal_blocking());
        assert!(dismissed.ready());
    }

    #[test]
    fn stale_updater_is_not_ready() {
        let out = output(42, vec![win(42, "osu! updater"), win(99, "osu!")]);
        let state = classify_client_windows(&out, &[42]);
        assert!(state.updater_only());
        assert!(!state.ready());
        assert_eq!(state.phase(), "updater");
    }

    #[test]
    fn loading_is_not_ready_and_main_menu_is_ready() {
        let loading = classify_client_windows(&output(42, vec![win(42, "osu! (loading)")]), &[42]);
        assert!(loading.loading_only());
        assert!(!loading.ready());
        let main = classify_client_windows(
            &output(42, vec![win(42, "osu!"), win(42, "osu! updater")]),
            &[42],
        );
        assert!(
            !main.ready(),
            "a lingering updater window must block readiness"
        );
        let clean = classify_client_windows(&output(42, vec![win(42, "osu!")]), &[42]);
        assert!(clean.ready());
        assert!(clean.client_focused);
        assert_eq!(clean.phase(), "main_menu");
    }

    #[test]
    fn ignores_windows_from_other_processes() {
        let out = output(7, vec![win(7, "osu!"), win(42, "osu!")]);
        let state = classify_client_windows(&out, &[42]);
        assert!(state.ready());
        assert!(!state.client_focused);
        assert_eq!(state.main_menu.len(), 1);
    }
}
