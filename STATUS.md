# STATUS — SigmaOS-term

## State: Beta (implemented)

Real Rust implementation of a terminal emulator launcher. Verified end-to-end
with stub binaries (`foot`/`xterm`): preference ordering, per-emulator argv
generation (`--` vs `-e`), env override, clean no-terminal error.

## What works

- Three-source detection: env override → terminals.list → PATH preference scan
- 15-entry SigmaOS preference order (Wayland-native first, xterm last)
- ExecStyle mapping for 30+ emulators (dash-e, double-dash, kgx `--`,
  wezterm `start --`, kitty `kitten @ launch --argv`, terminology shell-wrap)
- Session type detection (wayland/x11/tty)
- Detached spawn with null stdio; typed TermError
- `list`/`default`/`info`/`args`/`run`/`session`/`status`/`doctor` CLI
- 9 integration tests; clippy `-D warnings` clean; fmt clean

## Known limits

- Detection/launch only — no per-terminal config generation
- terminals.list desktop-id→binary mapping is heuristic
- Unknown exec styles pass command through raw
- No tab/session management into running terminals

## Next milestones

- Optional per-terminal config templates (foot/kitty/alacritty themes)
- `--tab`/`--window` launch modes where emulators support them
- Wayland vs X11 preference weighting in PREFERENCE_ORDER
