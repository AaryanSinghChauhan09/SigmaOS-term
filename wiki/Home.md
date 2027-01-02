# SigmaOS-term

Terminal launcher wrapper (foot/ghostty/kitty)

**Status:** Beta · stability `beta` · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `terminal-launcher`, `terminal-detection`, `exec-style-mapping`
- **Depends on:** none declared
- **Test evidence:** `9 integration tests on stub binaries; e2e verified foot/xterm argv + preference order; clippy -D warnings clean`
- **Next milestone:** Per-terminal config templates; --tab/--window modes; wayland/x11 preference weighting

## Overview

Terminal emulator detection and launch wrapper for SigmaOS. Finds installed
terminal emulators in a deterministic preference order, understands each
emulator's command-execution convention, and launches commands in a detached
terminal — the SigmaOS equivalent of `xdg-terminal-exec`.

## Features

- **Detection** from three sources, deduplicated:
  1. `$SIGMAOS_TERMINAL` / `$TERMINAL` environment override
  2. `/etc/xdg/terminals.list` (freedesktop spec; `SIGMAOS_TERMINALS_LIST`
     overrides the path)
  3. `PATH` scan in SigmaOS preference order
- **Preference order**: foot → ghostty → kitty → alacritty → wezterm →
  contour → ptyxis → GNOME/KDE/XFCE/MATE/LXDE terminals → terminology → st →
  xterm (Wayland-native and GPU terminals first, X11 legacy last)
- **Per-emulator exec styles**: `-e` (xterm/konsole/st…), `--` (foot/ghostty/
  alacritty), `-- COMMAND` (kgx/gnome-terminal), `start --` (wezterm),
  `kitten @ launch --argv` (kitty), shell-wrapped `-e` (terminology)
- **Session detection**: wayland / x11 / tty from `WAYLAND_DISPLAY`/`DISPLAY`
- **Detached launch**: spawns with null stdio so the terminal outlives the
  launcher

## Usage

```sh
sigmaos-term list                    # detected terminals (* = default)
sigmaos-term default                 # default terminal binary path
sigmaos-term info kitty              # details for one terminal
sigmaos-term args foot -- htop -d 5  # print launch argv (no spawn)
sigmaos-term run -- git status       # launch in default terminal
sigmaos-term run --term kitty -- nvim
sigmaos-term session                 # wayland|x11|tty
sigmaos-term status                  # environment summary
sigmaos-term doctor                  # diagnostics
```

Exit codes: `0` success, `1` usage/config/spawn failure, `2` unused.

## Environment

| Variable | Purpose |
| --- | --- |
| `SIGMAOS_TERMINAL` | Force a specific terminal (name or path); unknown → error |
| `TERMINAL` | Standard fallback override |
| `SIGMAOS_TERM_PATH` | Colon-separated binary search path (replaces `PATH` scan) |
| `SIGMAOS_TERMINALS_LIST` | Override `/etc/xdg/terminals.list` location |
| `SIGMAOS_SESSION_TYPE` | Force session type (testing) |
| `WAYLAND_DISPLAY` / `DISPLAY` | Session auto-detection |

## Testing

```sh
cargo test                                # 9 tests (stub binaries + fixtures)
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
```

Tests create stub executables in temp dirs and drive detection via
`SIGMAOS_TERM_PATH`/`SIGMAOS_TERMINALS_LIST`; env mutations are serialized on
a mutex and restored via guard.

## Known limits

- No per-terminal config generation (foot.ini, kitty.conf) — detection and
  launch only.
- `terminals.list` desktop-id → binary mapping is heuristic (last dotted
  component lowercased, plus `-terminal` suffix fallback).
- `ExecStyle::Unknown` terminals get the command appended raw — caller
  should verify before relying on exotic emulators.
- Does not manage tabs/sessions inside an already-running terminal
  (no `--tab`/`-e`-into-existing semantics beyond what each emulator offers).

## See Also

- `xdg-terminal-exec(1)` — freedesktop terminal launcher this complements
- `/etc/xdg/terminals.list(5)`
- SigmaOS desktop/session components in the fleet

## Links

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-term)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
