# SoftBezel: guide for agents

Windows tool in Rust that adds touch dead zones along the screen edges, for
small convertibles held in one hand in tablet mode. Open source project
(MIT).

## Language: English only

Everything committed to this repository is written in **English only**:
code, identifiers, comments, interface text (menus, tooltips, error
messages), config file template, scripts and their output, documentation,
commit messages, pull requests and issues. No other language in the repository, even
when the conversation with the user is in another language.

- [README.md](README.md): overview and usage.
- [TEST-PLAN.md](TEST-PLAN.md): manual tests with real fingers on the test
  machine.
- [ROADMAP.md](ROADMAP.md): list of features, available, planned and ideas.
  Features only: no changelog, no dates, no fixes, no project tasks. When a
  planned feature is finished, move it to "Available".

## Code layout

- `src/main.rs`: windows (bands and hidden control window), tray icon and its
  menu, layout, tablet mode tracking.
- `src/config.rs`: reading and writing `%APPDATA%\SoftBezel\config.ini`
  (`key = value`), command-line arguments. Unit tests.
- `src/autostart.rs`: start at sign-in (`SoftBezel` value under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
- `build.rs`: compiles the icons into the exe as resources (ID 1 = active,
  also the exe icon; ID 2 = inactive), with no build dependency: `rc.exe`
  from the Windows SDK with MSVC, `windres` with GNU.
- `assets/logo/`: the logo. The `.svg` files are the sources; the `.ico` files
  are generated from them by `tools/make-icons.cjs` (Node.js +
  `@resvg/resvg-js`, installed outside the repository) and committed. After
  changing an SVG, regenerate the `.ico` files.
- `tools/touch-inject-test.ps1`: absorption test using touch injection.
- `installer/softbezel.iss` + `installer/build.ps1`: Inno Setup 6 installer
  (per user, no administrator rights). The version comes from `Cargo.toml`.
  Never change the `AppId`. The installer stops SoftBezel by posting
  `WM_CLOSE` to the `SoftBezelCtl` window: keep that class name, and keep
  `WM_CLOSE` leading to a clean exit (tray icon removed). The Run value it
  writes must keep the same format as `autostart.rs` (`"<path>"`).
- `.github/workflows/ci.yml`: on every push and pull request, clippy, unit
  tests, release build, touch injection test (it works on hosted runners),
  installer; exe and installer uploaded as an artifact. On a `v*` tag, a
  GitHub release with the installer, the exe and `SHA256SUMS.txt` (`v0.*`
  and `vX.Y.Z-suffix` = pre-release).
- `.cargo/config.toml`: static C runtime with MSVC (no VC++ Redistributable
  needed).

Only dependency: `windows-sys` 0.61. Every Windows API module used must be
added to the `features` in `Cargo.toml`.

**Versioning**: `Cargo.toml` always holds the `0.0.0-dev` placeholder; never
bump it by hand. Local and untagged builds show "SoftBezel (dev build)" in
the tray menu and produce `softbezel-setup-dev.exe`. To publish a release,
push a `vX.Y.Z` tag: the CI replaces the placeholder in `Cargo.toml` and
`Cargo.lock` for that build only (not committed back).

## Build and check

```powershell
cargo build --release
cargo clippy --all-targets -- -D warnings     # must pass with no warnings
cargo test                                    # unit tests
.\target\release\softbezel.exe --debug --always  # red bands, even in PC mode
powershell -NoProfile -ExecutionPolicy Bypass -File tools\touch-inject-test.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File installer\build.ps1
```

- Toolchain on the development machine: `stable-x86_64-pc-windows-gnu`, plus
  WinLibs (MinGW), which provides the `dlltool` that windows-sys needs with
  GNU and the `windres` that `build.rs` needs. A terminal opened before the
  install doesn't see `cargo`: reload the PATH.
- Quit SoftBezel before rebuilding (the executable is locked) and before the
  test script: only one instance at a time (mutex
  `Local\SoftBezel.SingleInstance`).
- PowerShell 5.1 reads a `.ps1` without a BOM as ANSI text: scripts
  containing non-ASCII characters must be saved as UTF-8 **with** a BOM.
- From PowerShell, `$null` passed to a P/Invoke `string` parameter becomes
  `""`: call `FindWindow(class, null)` from C# code, not with `$null`.
- Launching a second SoftBezel shows a blocking "already running" message
  box: don't leave one behind on the user's screen when testing.

## Testing: what injection can't do

Touch injection (`InjectTouchInput`) does verify that a tap on a band doesn't
go through. However, it does **not** reproduce the mouse conversion of real
multitouch contacts: thumb resting + tap elsewhere gives no click with
injection, although it works with real fingers. Anything involving
multitouch, rotation or tablet mode must be validated with real fingers on
the test machine (Chuwi MiniBook X, 1920×1200, 150% scale): ask the user.

## How it works and rules to follow

- One `WS_POPUP` window per edge, `WS_EX_LAYERED | WS_EX_TOPMOST |
  WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`, opacity 1/255: invisible but
  touchable. `band_proc` returns 0 for `WM_POINTER*` without calling
  `DefWindowProc` (no conversion to mouse input), and never takes focus.
- A hidden control window handles the icon, the menu, display and mode
  changes (`WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_SETTINGCHANGE`), and a 2 s
  timer (reasserting topmost, reloading the config if the file changed).
- **Shared state**: `thread_local` `RefCell`, through `with_state`. Never
  call a Win32 API that sends a message (`SetWindowPos`, `ShowWindow`,
  `MessageBox`…) inside `with_state`: copy the state, release, then act.
  Otherwise the window procedure called back re-borrows the `RefCell` →
  panic → immediate abort (`panic = "abort"`).
- **Geometry**: physical pixels (Per Monitor V2 process), primary screen,
  computed on the work area (`rcWork`) so the taskbar is never covered. Top
  of the side bands left free (`corner`). Everything is read in the current
  orientation: no need to know the rotation direction.
- **Tablet mode**: `SM_CONVERTIBLESLATEMODE` (0 = tablet), read again on
  every `WM_SETTINGCHANGE`. Only real mode changes are acted on, so a manual
  toggle made from the icon isn't overridden.
- **Configuration**: the `config.ini` file is the source of truth. The future
  settings panel must write it, and SoftBezel will reload it on its own.
  Command-line arguments only override it for the session: never write them
  to the file.

## Git and GitHub

- Repository: <https://github.com/willoucom/softbezel>
