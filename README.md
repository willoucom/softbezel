# SoftBezel

Configurable touch dead zones on the edges of a Windows screen.
For small convertibles (Chuwi MiniBook X, etc.) that you can't hold in one
hand without resting your thumb on the screen.

## How it works

SoftBezel places a thin, nearly invisible band (opacity 1/255), always on top,
along the chosen edges. Touch contacts landing on it are absorbed: the band
doesn't pass pointer messages to `DefWindowProc`, so there is no click and no
conversion to mouse input, and the window underneath never receives them. The
band never takes focus.

## Installing

Download `softbezel-setup-<version>.exe` from the
[releases](https://github.com/willoucom/softbezel/releases) and run it. The
installer doesn't need administrator rights: SoftBezel is installed for the
current user in `%LOCALAPPDATA%\Programs\SoftBezel`, with a Start menu
shortcut and an optional "Start at sign-in". Uninstall it from Settings →
Apps.

The installer and executable are not signed yet: Windows SmartScreen may show
a warning ("More info" → "Run anyway"). A standalone `softbezel.exe` is also
available in each release.

## Building (on Windows)

```powershell
# Rust: https://rustup.rs (MSVC toolchain by default)
cargo build --release
# -> target\release\softbezel.exe

# Installer (Inno Setup 6: winget install JRSoftware.InnoSetup)
powershell -NoProfile -ExecutionPolicy Bypass -File installer\build.ps1
# -> target\installer\softbezel-setup-dev.exe
```

Local builds are "dev" builds. Releases are built by the CI from a `vX.Y.Z`
git tag, which sets the version.

The icons are compiled into the executable with `rc.exe` from the Windows SDK
(installed with the Visual Studio C++ build tools). With the GNU toolchain
(`x86_64-pc-windows-gnu`), they are compiled with `windres` instead, and
`windows-sys` also needs `dlltool`: both are provided by MinGW (for example
WinLibs).

## Usage

Run `softbezel.exe` without arguments. By default: 60 px bands on the left
and right, active only in **tablet mode** (screen folded back or keyboard
detached). They disappear as soon as you go back to PC mode, so they don't
get in the way of the mouse or touchpad.

MiniBook X reference (10.5", 1920×1200, ~215 dpi): 60 px ≈ 7 mm.

### Configuration

Settings live in `%APPDATA%\SoftBezel\config.ini`, created on first launch.
Tray icon menu → **Edit configuration…** to open it. Every save is applied
within a few seconds, without restarting SoftBezel. If the file is invalid, a
message shows the faulty line and the current settings are kept.

```ini
left = 60           # band width in physical pixels (0 = no band)
right = 60
top = 0
bottom = 0
corner = auto       # top area left free on the side bands (px, or auto)
tablet_only = true  # false: bands always active
```

For a single session, command-line arguments take precedence over the file.
As soon as one edge is given, the others are set to 0:

```powershell
softbezel.exe --left 70 --right 70     # widths in physical pixels
softbezel.exe --bottom 50 --debug      # bands shown in red
softbezel.exe --all 40                 # all four edges
softbezel.exe --corner 90 --always     # 90 px free at the top, active in PC mode
```

### Notification area icon

- **tap**: enable / disable, until the next mode change;
- **long press or right-click**: menu (detected mode, Active, Only in tablet
  mode, Show zones, Start at sign-in, Edit configuration, Quit).

"Start at sign-in" adds SoftBezel to the user's sign-in (`Run` key, no
administrator rights needed). If the executable is moved, the option must be
checked again.

Edges follow the current screen orientation: "left" stays the left edge after
a rotation.

Bands never cover the taskbar (they stop at the work area). The left and
right bands also leave the top of the screen free, to keep close buttons and
tabs reachable: 48 logical px by default (72 px at 150%), adjustable with
`corner` (in physical pixels).

## Known limitations

- The bands also block the mouse and the pen (not a big deal: by default,
  they are only active in tablet mode).
- Not above windows run as administrator, nor above some system elements
  (Start menu, notification center): that would require `uiAccess` and a
  signed executable.
- Primary screen only.
- Windows edge gestures are not affected: disable them separately
  (`AllowEdgeSwipe` = 0).

## Test plan

See [TEST-PLAN.md](TEST-PLAN.md).

## Roadmap

See [ROADMAP.md](ROADMAP.md).

## License

MIT
