#![forbid(unsafe_code)]

//! SigmaOS-term — CLI entry point.
//!
//! Commands:
//!   sigmaos-term list                 detected terminals (preferred marked *)
//!   sigmaos-term default              default terminal path
//!   sigmaos-term info NAME            details for a terminal
//!   sigmaos-term args NAME -- CMD...  print launch argv (no spawn)
//!   sigmaos-term run [--term NAME] -- CMD...   launch in terminal
//!   sigmaos-term session              session type
//!   sigmaos-term status               environment status
//!   sigmaos-term doctor               diagnostics
//!   sigmaos-term --help
//!
//! Env: SIGMAOS_TERMINAL, SIGMAOS_TERM_PATH, SIGMAOS_TERMINALS_LIST,
//!      SIGMAOS_SESSION_TYPE (test hooks); TERMINAL/WAYLAND_DISPLAY/DISPLAY.

use sigmaos_term_lib as st;
use std::process::ExitCode;

fn usage() -> &'static str {
    "usage:\n\
     \x20 sigmaos-term list\n\
     \x20 sigmaos-term default\n\
     \x20 sigmaos-term info NAME\n\
     \x20 sigmaos-term args NAME -- CMD [ARGS...]\n\
     \x20 sigmaos-term run [--term NAME] -- CMD [ARGS...]\n\
     \x20 sigmaos-term session\n\
     \x20 sigmaos-term status\n\
     \x20 sigmaos-term doctor\n\
     \x20 sigmaos-term --help"
}

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-term: {msg}");
    ExitCode::FAILURE
}

/// Split args at `--`; returns (before, command).
fn split_dashdash(args: &[String]) -> (Vec<String>, Vec<String>) {
    if let Some(pos) = args.iter().position(|a| a == "--") {
        (args[..pos].to_vec(), args[pos + 1..].to_vec())
    } else {
        (args.to_vec(), Vec::new())
    }
}

fn find_terminal(name: &str) -> Result<st::Terminal, ExitCode> {
    let ts = st::terminals();
    ts.into_iter().find(|t| t.name == name).ok_or_else(|| {
        eprintln!("sigmaos-term: terminal not installed: {name} (see `list`)");
        ExitCode::FAILURE
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        eprintln!("{}", usage());
        return ExitCode::FAILURE;
    };
    match cmd.as_str() {
        "list" => {
            let ts = st::terminals();
            if ts.is_empty() {
                println!("no terminal emulators detected");
                return ExitCode::SUCCESS;
            }
            for t in ts {
                println!(
                    "{} {:<24} {:<12} {}",
                    if t.preferred { "*" } else { " " },
                    t.name,
                    format!("{:?}", t.exec_style),
                    t.source
                );
            }
            ExitCode::SUCCESS
        }
        "default" => match st::default_terminal() {
            Ok(t) => {
                println!("{}", t.path.display());
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        },
        "info" => {
            let Some(name) = args.get(1) else {
                eprintln!("{}", usage());
                return ExitCode::FAILURE;
            };
            match st::info(name) {
                Some(s) => {
                    println!("{s}");
                    ExitCode::SUCCESS
                }
                None => fail(format!("unknown terminal: {name}")),
            }
        }
        "args" => {
            if args.len() < 3 {
                eprintln!("{}", usage());
                return ExitCode::FAILURE;
            }
            let name = &args[1];
            let (_, command) = split_dashdash(&args[2..]);
            if command.is_empty() {
                return fail("args needs a command after --");
            }
            match find_terminal(name) {
                Ok(t) => {
                    for a in st::launch_args(&t, &command) {
                        println!("{a}");
                    }
                    ExitCode::SUCCESS
                }
                Err(c) => c,
            }
        }
        "run" => {
            let (opts, command) = split_dashdash(&args[1..]);
            if command.is_empty() {
                eprintln!("{}", usage());
                return ExitCode::FAILURE;
            }
            let term = if let Some(pos) = opts.iter().position(|a| a == "--term") {
                let Some(n) = opts.get(pos + 1) else {
                    return fail("--term needs a name");
                };
                match find_terminal(n) {
                    Ok(t) => t,
                    Err(c) => return c,
                }
            } else {
                match st::default_terminal() {
                    Ok(t) => t,
                    Err(e) => return fail(e),
                }
            };
            match st::launch(&term, &command) {
                Ok(_) => {
                    println!("launched {} in {}", command.join(" "), term.name);
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "session" => {
            println!("{}", st::session_type());
            ExitCode::SUCCESS
        }
        "status" => {
            println!("{}", st::status());
            ExitCode::SUCCESS
        }
        "doctor" => {
            let ts = st::terminals();
            if ts.is_empty() {
                println!("no terminals detected — install foot/kitty/alacritty/xterm");
                return ExitCode::FAILURE;
            }
            for t in &ts {
                println!("{}: {} ({})", t.name, t.path.display(), t.source);
            }
            println!("session: {}", st::session_type());
            ExitCode::SUCCESS
        }
        "-h" | "--help" | "help" => {
            println!("{}", usage());
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("sigmaos-term: unknown command: {other}\n{}", usage());
            ExitCode::FAILURE
        }
    }
}
