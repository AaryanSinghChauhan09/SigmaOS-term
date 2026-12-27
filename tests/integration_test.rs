//! Integration tests for sigmaos-term.
//!
//! Detection functions read process env — tests serialize on ENV_LOCK and
//! restore env afterwards.

use sigmaos_term_lib as st;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

struct EnvGuard(Vec<(&'static str, Option<String>)>);

impl EnvGuard {
    fn set(vars: &[(&'static str, Option<String>)]) -> Self {
        let saved: Vec<_> = vars
            .iter()
            .map(|(k, _)| (*k, std::env::var(k).ok()))
            .collect();
        for (k, v) in vars {
            match v {
                Some(val) => std::env::set_var(k, val),
                None => std::env::remove_var(k),
            }
        }
        EnvGuard(saved)
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (k, v) in self.0.drain(..) {
            match v {
                Some(val) => std::env::set_var(k, val),
                None => std::env::remove_var(k),
            }
        }
    }
}

/// Make a temp dir with stub executables; returns (dir, guard already set
/// via SIGMAOS_TERM_PATH by caller).
fn stub_bin(names: &[&str]) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("term-test-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for n in names {
        let p = dir.join(n);
        fs::write(&p, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    dir
}

#[test]
fn parse_terminals_list_skips_comments() {
    let ids = st::parse_terminals_list("# comment\norg.gnome.Terminal.desktop\n\nkitty.desktop\n");
    assert_eq!(ids, ["org.gnome.Terminal", "kitty"]);
}

#[test]
fn exec_styles_cover_known_emulators() {
    let t = |n: &str| st::Terminal {
        name: n.into(),
        path: PathBuf::from("/bin/true"),
        exec_style: st::exec_style_for_test(n),
        source: "test".into(),
        preferred: false,
    };
    let cmd = vec!["ls".to_string(), "-la".to_string()];
    assert_eq!(st::launch_args(&t("xterm"), &cmd), ["-e", "ls", "-la"]);
    assert_eq!(st::launch_args(&t("foot"), &cmd), ["--", "ls", "-la"]);
    assert_eq!(
        st::launch_args(&t("kitty"), &cmd),
        ["kitten", "@", "launch", "--argv", "ls", "-la"]
    );
    assert_eq!(
        st::launch_args(&t("wezterm"), &cmd),
        ["start", "--", "ls", "-la"]
    );
    assert_eq!(
        st::launch_args(&t("gnome-terminal"), &cmd),
        ["--", "ls", "-la"]
    );
    assert_eq!(st::launch_args(&t("terminology"), &cmd), ["-e", "ls -la"]);
}

#[test]
fn preference_order_has_sigmaos_favorites_first() {
    assert_eq!(st::PREFERENCE_ORDER[0], "foot");
    assert_eq!(st::PREFERENCE_ORDER[1], "ghostty");
    assert_eq!(st::PREFERENCE_ORDER.last(), Some(&"xterm"));
}

#[test]
fn detects_stub_terminals_in_preference_order() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = stub_bin(&["xterm", "foot", "alacritty"]);
    let list = dir.join("terminals.list");
    fs::write(&list, "").unwrap();
    let _g = EnvGuard::set(&[
        ("SIGMAOS_TERM_PATH", Some(dir.display().to_string())),
        ("SIGMAOS_TERMINALS_LIST", Some(list.display().to_string())),
        ("SIGMAOS_TERMINAL", None),
        ("TERMINAL", None),
        ("SIGMAOS_SESSION_TYPE", Some("wayland".into())),
    ]);
    let ts = st::terminals();
    let names: Vec<_> = ts.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["foot", "alacritty", "xterm"]);
    assert!(ts[0].preferred);
    let d = st::default_terminal().unwrap();
    assert_eq!(d.name, "foot");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn sigmaos_terminal_env_overrides_default() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = stub_bin(&["foot", "xterm"]);
    let list = dir.join("terminals.list");
    fs::write(&list, "").unwrap();
    let _g = EnvGuard::set(&[
        ("SIGMAOS_TERM_PATH", Some(dir.display().to_string())),
        ("SIGMAOS_TERMINALS_LIST", Some(list.display().to_string())),
        ("SIGMAOS_TERMINAL", Some("xterm".into())),
        ("TERMINAL", None),
    ]);
    let d = st::default_terminal().unwrap();
    assert_eq!(d.name, "xterm");
    assert_eq!(d.source, "$SIGMAOS_TERMINAL");
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn unknown_sigmaos_terminal_errors() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = stub_bin(&["foot"]);
    let list = dir.join("terminals.list");
    fs::write(&list, "").unwrap();
    let _g = EnvGuard::set(&[
        ("SIGMAOS_TERM_PATH", Some(dir.display().to_string())),
        ("SIGMAOS_TERMINALS_LIST", Some(list.display().to_string())),
        ("SIGMAOS_TERMINAL", Some("nonexistent-term".into())),
        ("TERMINAL", None),
    ]);
    assert!(matches!(
        st::default_terminal(),
        Err(st::TermError::NotInstalled(_))
    ));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn no_terminals_is_clean_error() {
    let _lock = ENV_LOCK.lock().unwrap();
    let empty = stub_bin(&[]);
    let list = empty.join("terminals.list");
    fs::write(&list, "").unwrap();
    let _g = EnvGuard::set(&[
        ("SIGMAOS_TERM_PATH", Some(empty.display().to_string())),
        ("SIGMAOS_TERMINALS_LIST", Some(list.display().to_string())),
        ("SIGMAOS_TERMINAL", None),
        ("TERMINAL", None),
    ]);
    assert!(matches!(
        st::default_terminal(),
        Err(st::TermError::NoTerminal)
    ));
    fs::remove_dir_all(&empty).ok();
}

#[test]
fn session_type_detection() {
    let _lock = ENV_LOCK.lock().unwrap();
    let _g = EnvGuard::set(&[("SIGMAOS_SESSION_TYPE", Some("x11".into()))]);
    assert_eq!(st::session_type(), "x11");
}

#[test]
fn info_describes_known_terminal() {
    let _lock = ENV_LOCK.lock().unwrap();
    let dir = stub_bin(&["kitty"]);
    let list = dir.join("terminals.list");
    fs::write(&list, "").unwrap();
    let _g = EnvGuard::set(&[
        ("SIGMAOS_TERM_PATH", Some(dir.display().to_string())),
        ("SIGMAOS_TERMINALS_LIST", Some(list.display().to_string())),
        ("SIGMAOS_TERMINAL", None),
        ("TERMINAL", None),
    ]);
    let s = st::info("kitty").unwrap();
    assert!(s.contains("Kitty"));
    assert!(s.contains("exec style"));
    fs::remove_dir_all(&dir).ok();
}
