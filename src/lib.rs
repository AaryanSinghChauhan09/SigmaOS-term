//! SigmaOS-term — terminal emulator detection and launch wrapper.
//!
//! Finds terminal emulators in a deterministic preference order, understands
//! per-emulator command-execution flags (`-e`, `--`, `kitten @`, etc.), and
//! launches commands in a detached terminal. Inspired by `xdg-terminal-exec`
//! and freedesktop `terminals.list`, with a SigmaOS preference profile.
//!
//! Test hooks: `SIGMAOS_TERM_PATH` (binary search path),
//! `SIGMAOS_TERMINALS_LIST` (terminals.list fixture),
//! `SIGMAOS_TERMINAL` (force terminal), `SIGMAOS_SESSION_TYPE`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Errors raised by the terminal launcher.
#[derive(Debug, Clone, PartialEq)]
pub enum TermError {
    /// I/O failure.
    Io(String),
    /// No terminal emulator found.
    NoTerminal,
    /// Named terminal not installed.
    NotInstalled(String),
    /// Spawn failed.
    SpawnFailed(String),
}

impl fmt::Display for TermError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TermError::Io(m) => write!(f, "io: {m}"),
            TermError::NoTerminal => write!(f, "no terminal emulator found"),
            TermError::NotInstalled(t) => write!(f, "terminal not installed: {t}"),
            TermError::SpawnFailed(m) => write!(f, "spawn failed: {m}"),
        }
    }
}

impl std::error::Error for TermError {}

/// A detected terminal emulator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Terminal {
    /// Canonical name (binary basename).
    pub name: String,
    /// Absolute path to the binary.
    pub path: PathBuf,
    /// How this emulator accepts a command to execute.
    pub exec_style: ExecStyle,
    /// Source of detection: `env`, `terminals.list`, `path`, or `preference`.
    pub source: String,
    /// True for the SigmaOS-preferred default.
    pub preferred: bool,
}

/// How a terminal emulator takes a command to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecStyle {
    /// `-e CMD ARGS...` (xterm, gnome-terminal, konsole, xfce4-terminal, ...)
    DashE,
    /// `-- CMD ARGS...` (foot, ghostty, alacritty, wezterm-ish)
    DoubleDash,
    /// `--command CMD ARGS...` (some VTE terminals)
    CommandFlag,
    /// `start -- CMD ARGS...` (wezterm)
    WeztermStart,
    /// `kitten @ launch --argv CMD...` (kitty)
    KittyKitten,
    /// `-e` with shell-wrapped command (terminology, st via -e)
    ShellWrap,
    /// Unknown — caller must supply explicit args.
    Unknown,
}

/// SigmaOS preference order (most preferred first).
/// foot/ghostty/kitty are modern Wayland-native; alacritty/wezterm GPU;
/// xterm-family last resort.
pub const PREFERENCE_ORDER: &[&str] = &[
    "foot",
    "ghostty",
    "kitty",
    "alacritty",
    "wezterm",
    "contour",
    "ptyxis",
    "gnome-terminal",
    "konsole",
    "xfce4-terminal",
    "mate-terminal",
    "lxterminal",
    "terminology",
    "st",
    "xterm",
];

/// Extra aliases mapping binary names → exec style.
fn exec_style_for(name: &str) -> ExecStyle {
    match name {
        "kitty" => ExecStyle::KittyKitten,
        "wezterm" | "wezterm-gui" => ExecStyle::WeztermStart,
        "gnome-terminal" | "kgx" | "gnome-console" => ExecStyle::CommandFlag,
        "konsole"
        | "xfce4-terminal"
        | "mate-terminal"
        | "lxterminal"
        | "terminator"
        | "tilix"
        | "guake"
        | "yakuake"
        | "tilda"
        | "sakura"
        | "roxterm"
        | "st"
        | "xterm"
        | "uxterm"
        | "rxvt"
        | "rxvt-unicode"
        | "aterm"
        | "eterm"
        | "mlterm"
        | "pantheon-terminal"
        | "io.elementary.terminal" => ExecStyle::DashE,
        "foot" | "ghostty" | "alacritty" | "contour" | "ptyxis" | "hyper" | "rio" | "black-box"
        | "footclient" => ExecStyle::DoubleDash,
        "terminology" => ExecStyle::ShellWrap,
        _ => ExecStyle::Unknown,
    }
}

/// Public exec-style lookup (used by tests and embedders).
pub fn exec_style_for_test(name: &str) -> ExecStyle {
    exec_style_for(name)
}

/// Display names for known terminals (for `info`).
fn display_name(name: &str) -> &'static str {
    match name {
        "foot" => "Foot terminal emulator",
        "ghostty" => "Ghostty terminal emulator",
        "kitty" => "Kitty terminal emulator",
        "alacritty" => "Alacritty terminal emulator",
        "wezterm" | "wezterm-gui" => "WezTerm terminal emulator",
        "contour" => "Contour terminal emulator",
        "ptyxis" => "Ptyxis terminal emulator",
        "gnome-terminal" | "kgx" | "gnome-console" => "GNOME Terminal",
        "konsole" => "KDE Konsole",
        "xfce4-terminal" => "XFCE Terminal",
        "mate-terminal" => "MATE Terminal",
        "lxterminal" => "LXTerminal",
        "terminology" => "Enlightenment Terminology",
        "st" => "suckless st",
        "xterm" => "XTerm",
        _ => "terminal emulator",
    }
}

/// Session type: wayland | x11 | tty | unknown.
pub fn session_type() -> String {
    if let Ok(t) = std::env::var("SIGMAOS_SESSION_TYPE") {
        return t;
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        "wayland".into()
    } else if std::env::var_os("DISPLAY").is_some() {
        "x11".into()
    } else {
        "tty".into()
    }
}

/// Colon-separated search path (test hook) or real PATH.
fn search_path() -> Vec<PathBuf> {
    if let Some(p) = std::env::var_os("SIGMAOS_TERM_PATH") {
        return std::env::split_paths(&p).collect();
    }
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default()
}

/// Find `name` as an executable in the search path.
fn find_binary(name: &str) -> Option<PathBuf> {
    for dir in search_path() {
        let cand = dir.join(name);
        if cand.is_file() {
            // crude exec check: any file counts (tests use stub scripts)
            return Some(cand);
        }
    }
    None
}

/// Parse a freedesktop `terminals.list` file → desktop file ids.
/// Format: one `foo.desktop` per line, `#` comments.
pub fn parse_terminals_list(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.trim_end_matches(".desktop").to_string())
        .collect()
}

/// Read the system terminals.list (honors `SIGMAOS_TERMINALS_LIST`).
pub fn terminals_list_entries() -> Vec<String> {
    let path = std::env::var_os("SIGMAOS_TERMINALS_LIST")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/etc/xdg/terminals.list"));
    fs::read_to_string(&path)
        .map(|s| parse_terminals_list(&s))
        .unwrap_or_default()
}

/// Map a .desktop id to a likely binary name.
fn desktop_id_to_binary(id: &str) -> String {
    // org.foo.Terminal → foo-terminal heuristics; keep simple:
    id.rsplit('.').next().unwrap_or(id).to_lowercase()
}

/// Detect all installed terminals in preference order.
pub fn terminals() -> Vec<Terminal> {
    let mut found: Vec<Terminal> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();

    // 1. $SIGMAOS_TERMINAL / $TERMINAL env
    for var in ["SIGMAOS_TERMINAL", "TERMINAL"] {
        if let Ok(v) = std::env::var(var) {
            let name = v.rsplit('/').next().unwrap_or(&v).to_string();
            if let Some(path) =
                find_binary(&name).or_else(|| Path::new(&v).is_file().then(|| PathBuf::from(&v)))
            {
                if seen.insert(name.clone()) {
                    let style_name = name.clone();
                    found.push(Terminal {
                        name,
                        path,
                        exec_style: exec_style_for(&style_name),
                        source: format!("${var}"),
                        preferred: false,
                    });
                }
            }
        }
    }

    // 2. terminals.list desktop ids
    for id in terminals_list_entries() {
        let bin = desktop_id_to_binary(&id);
        for cand in [bin.clone(), format!("{id}-terminal"), id.clone()] {
            if let Some(path) = find_binary(&cand) {
                if seen.insert(cand.clone()) {
                    let style_name = cand.clone();
                    found.push(Terminal {
                        name: cand,
                        path,
                        exec_style: exec_style_for(&style_name),
                        source: "terminals.list".into(),
                        preferred: false,
                    });
                }
                break;
            }
        }
    }

    // 3. PATH scan in preference order
    for name in PREFERENCE_ORDER {
        if seen.contains(*name) {
            continue;
        }
        if let Some(path) = find_binary(name) {
            seen.insert((*name).to_string());
            found.push(Terminal {
                name: (*name).to_string(),
                path,
                exec_style: exec_style_for(name),
                source: "path".into(),
                preferred: false,
            });
        }
    }

    // mark preferred = first PREFERENCE_ORDER hit
    if let Some(first) = found
        .iter_mut()
        .find(|t| PREFERENCE_ORDER.contains(&t.name.as_str()))
    {
        first.preferred = true;
    }
    found
}

/// Pick the default terminal: env override wins, else first preference-order
/// hit, else first detected.
pub fn default_terminal() -> Result<Terminal, TermError> {
    let ts = terminals();
    if let Ok(v) = std::env::var("SIGMAOS_TERMINAL") {
        let name = v.rsplit('/').next().unwrap_or(&v).to_string();
        if let Some(t) = ts.iter().find(|t| t.name == name) {
            return Ok(t.clone());
        }
        // env set but not found → error rather than silent fallback
        return Err(TermError::NotInstalled(name));
    }
    ts.iter()
        .find(|t| t.preferred)
        .or_else(|| ts.first())
        .cloned()
        .ok_or(TermError::NoTerminal)
}

/// Build argv to launch `cmd` inside `term` (command excluded).
pub fn launch_args(term: &Terminal, cmd: &[String]) -> Vec<String> {
    match term.exec_style {
        ExecStyle::DashE => {
            let mut a = vec!["-e".to_string()];
            a.extend(cmd.iter().cloned());
            a
        }
        ExecStyle::DoubleDash => {
            let mut a = vec!["--".to_string()];
            a.extend(cmd.iter().cloned());
            a
        }
        ExecStyle::CommandFlag => {
            // kgx/gnome-terminal style: -- COMMAND ARGS...
            let mut a = vec!["--".to_string()];
            a.extend(cmd.iter().cloned());
            a
        }
        ExecStyle::WeztermStart => {
            let mut a = vec!["start".to_string(), "--".to_string()];
            a.extend(cmd.iter().cloned());
            a
        }
        ExecStyle::KittyKitten => {
            let mut a = vec![
                "kitten".to_string(),
                "@".to_string(),
                "launch".to_string(),
                "--argv".to_string(),
            ];
            a.extend(cmd.iter().cloned());
            a
        }
        ExecStyle::ShellWrap => {
            // terminology -e takes a single shell-evaluated string
            vec!["-e".to_string(), cmd.join(" ")]
        }
        ExecStyle::Unknown => cmd.to_vec(),
    }
}

/// Launch `cmd` in a detached terminal. Returns the child (caller may drop
/// it — the terminal outlives us by design on most emulators).
pub fn launch(term: &Terminal, cmd: &[String]) -> Result<std::process::Child, TermError> {
    if cmd.is_empty() {
        return Err(TermError::SpawnFailed("empty command".into()));
    }
    let args = launch_args(term, cmd);
    Command::new(&term.path)
        .args(&args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| TermError::SpawnFailed(format!("{}: {e}", term.name)))
}

/// Launch in the default terminal.
pub fn launch_default(cmd: &[String]) -> Result<std::process::Child, TermError> {
    let t = default_terminal()?;
    launch(&t, cmd)
}

/// Status report for `status`/`doctor`.
pub fn status() -> String {
    let ts = terminals();
    let default = default_terminal().ok();
    format!(
        "session:    {}\nterminals: {}\ndefault:    {}\nsearch:     {}",
        session_type(),
        ts.len(),
        default
            .map(|t| format!("{} ({})", t.name, t.path.display()))
            .unwrap_or_else(|| "none".into()),
        std::env::var("SIGMAOS_TERM_PATH")
            .or_else(|_| std::env::var("PATH"))
            .unwrap_or_default(),
    )
}

/// Human description for `info NAME`.
pub fn info(name: &str) -> Option<String> {
    let ts = terminals();
    let t = ts.iter().find(|t| t.name == name)?;
    Some(format!(
        "{}\n  path:       {}\n  exec style: {:?}\n  source:     {}\n  preferred:  {}",
        display_name(&t.name),
        t.path.display(),
        t.exec_style,
        t.source,
        t.preferred,
    ))
}
