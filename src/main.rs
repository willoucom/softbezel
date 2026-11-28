//! SoftBezel.
//!
//! Places nearly invisible, always-on-top bands along the screen edges.
//! Touch contacts landing on them are absorbed (no click, no promotion to
//! mouse input) and therefore never reach the window underneath.
//!
//! Settings: `%APPDATA%\SoftBezel\config.ini` (see `config.rs`), overridden
//! for the session by `--left N`, `--right N`, `--top N`, `--bottom N`,
//! `--all N`, `--corner N`, `--always`, `--debug`.

#![windows_subsystem = "windows"]

mod autostart;
mod config;

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::SystemTime;

use config::Settings;
use windows_sys::core::BOOL;
use windows_sys::w;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForSystem, GetSystemMetricsForDpi, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::Controls::{
    SetWindowFeedbackSetting, FEEDBACK_GESTURE_PRESSANDTAP, FEEDBACK_TOUCH_CONTACTVISUALIZATION,
    FEEDBACK_TOUCH_PRESSANDHOLD, FEEDBACK_TOUCH_RIGHTTAP, FEEDBACK_TOUCH_TAP, FEEDBACK_TYPE,
};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const APP_TRAY_MSG: u32 = WM_APP + 1;
const ID_TOGGLE: usize = 1001;
const ID_DEBUG: usize = 1002;
const ID_QUIT: usize = 1003;
const ID_AUTO: usize = 1004;
const ID_AUTOSTART: usize = 1005;
const ID_EDIT_CONFIG: usize = 1006;
/// Every 2 s: reassert topmost and reload the config if it changed.
const TIMER_TICK: usize = 1;
/// Icon resources compiled in by `build.rs` (`assets/logo`).
const ICON_ACTIVE: usize = 1;
const ICON_INACTIVE: usize = 2;

// Pointer messages (Windows 8+), defined locally to be safe.
const PTR_UPDATE: u32 = 0x0245;
const PTR_DOWN: u32 = 0x0246;
const PTR_UP: u32 = 0x0247;
const PTR_ENTER: u32 = 0x0249;
const PTR_LEAVE: u32 = 0x024A;
const PTR_ACTIVATE: u32 = 0x024B;
const PTR_CAPTURECHANGED: u32 = 0x024C;
const PTR_PA_NOACTIVATE: LRESULT = 3;

struct State {
    /// Effective settings: config file + command-line arguments.
    settings: Settings,
    debug: bool,
    enabled: bool,
    /// Last known tablet mode, so we only react to real changes
    /// (WM_SETTINGCHANGE arrives for many other reasons, and we don't want to
    /// override a manual toggle made from the tray icon).
    tablet: bool,
    /// Config file timestamp at the last load (change detection).
    config_mtime: Option<SystemTime>,
    bands: [HWND; 4], // left, right, top, bottom
    ctl: HWND,
    taskbar_created: u32,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.borrow_mut().as_mut().map(f))
}

/// Version shown to the user. `Cargo.toml` holds the `0.0.0-dev` placeholder,
/// which the CI replaces with the version of the git tag when releasing.
fn version_label() -> String {
    match env!("CARGO_PKG_VERSION") {
        "0.0.0-dev" => "SoftBezel (dev build)".to_string(),
        v => format!("SoftBezel {v}"),
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn error_box(msg: &str) {
    let m = wide(msg);
    unsafe {
        MessageBoxW(null_mut(), m.as_ptr(), w!("SoftBezel"), MB_ICONERROR);
    }
}

/// Settings from the file (or defaults if it is invalid, with a message),
/// then command-line arguments on top. An argument error is fatal; a file
/// error is not.
fn load_settings() -> Result<(Settings, bool), String> {
    let file = config::load().unwrap_or_else(|e| {
        error_box(&format!("Invalid configuration, using default values.\n\n{e}"));
        Settings::default()
    });
    config::apply_args(file, std::env::args().skip(1))
}

/// Default height of the free area at the top of the side bands, in logical
/// pixels (96 dpi): covers the title bar and its buttons (close, maximize…)
/// of maximized windows, Edge tabs included.
const DEFAULT_CORNER_DIP: i32 = 48;

/// Work area (primary screen minus the taskbar, wherever it is) and
/// effective dpi of the primary screen.
fn primary_work_area() -> (RECT, u32) {
    unsafe {
        let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let work = if GetMonitorInfoW(mon, &mut mi) != 0 {
            mi.rcWork
        } else {
            RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) }
        };
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) != 0 {
            dpi_x = 96;
        }
        (work, dpi_x)
    }
}

/// Rectangle (x, y, width, height) of each band on the primary screen.
///
/// Everything is computed in the current orientation: after a rotation,
/// Windows already returns rotated dimensions and work area, so "left",
/// "right" and "bottom" follow the screen as it is held, without needing to
/// know the rotation direction.
///
/// - Bands stop at the work area: the taskbar is never covered.
/// - Side bands leave the top `corner` pixels free: close buttons on the
///   right, back button/tabs on the left.
fn band_rects(s: &Settings) -> [(i32, i32, i32, i32); 4] {
    let (work, dpi) = primary_work_area();
    let corner = s.corner.unwrap_or(DEFAULT_CORNER_DIP * dpi as i32 / 96);
    let w = work.right - work.left;
    let side_top = work.top + corner;
    let side_h = (work.bottom - side_top).max(0);
    [
        (work.left, side_top, s.left, side_h),
        (work.right - s.right, side_top, s.right, side_h),
        (work.left, work.top, w, s.top),
        (work.left, work.bottom - s.bottom, w, s.bottom),
    ]
}

// Rule: never call a Win32 API that may send a message (SetWindowPos,
// ShowWindow, MessageBox…) inside `with_state`, otherwise the window
// procedure called back re-borrows the RefCell → panic → abort. Copy the
// state, release the borrow, then act.

fn apply_layout() {
    let Some((settings, debug, enabled, bands)) =
        with_state(|st| (st.settings, st.debug, st.enabled, st.bands))
    else {
        return;
    };
    let rects = band_rects(&settings);
    // Alpha 1: invisible to the eye, but the window stays "touchable".
    let alpha: u8 = if debug { 110 } else { 1 };
    for (&hwnd, (x, y, cx, cy)) in bands.iter().zip(rects) {
        unsafe {
            SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
            if enabled && cx > 0 && cy > 0 {
                SetWindowPos(hwnd, HWND_TOPMOST, x, y, cx, cy, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                InvalidateRect(hwnd, null(), 1);
            } else {
                ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
    update_tray(NIM_MODIFY);
}

/// Other always-on-top windows (taskbar…) can come back in front: move back
/// on top regularly.
fn reassert_topmost() {
    let Some((enabled, bands)) = with_state(|st| (st.enabled, st.bands)) else { return };
    if !enabled {
        return;
    }
    for hwnd in bands {
        unsafe {
            if IsWindowVisible(hwnd) != 0 {
                SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
}

/// Reloads the config if the file changed (edited by hand, future panel).
fn reload_config_if_changed() {
    let now = config::mtime();
    let Some(changed) = with_state(|st| {
        let changed = st.config_mtime != now;
        st.config_mtime = now;
        changed
    }) else {
        return;
    };
    if !changed {
        return;
    }
    // Invalid file (typo while editing…): warn and keep the current settings
    // rather than falling back to defaults.
    let file = match config::load() {
        Ok(f) => f,
        Err(e) => {
            return error_box(&format!("Invalid configuration, current settings kept.\n\n{e}"));
        }
    };
    // Arguments were already validated at startup: no error possible here.
    let Ok((settings, _)) = config::apply_args(file, std::env::args().skip(1)) else { return };
    with_state(|st| {
        if st.settings.tablet_only != settings.tablet_only {
            st.enabled = !settings.tablet_only || st.tablet;
        }
        st.settings = settings;
    });
    apply_layout();
}

/// Tablet mode: keyboard folded back or detached. Windows 10/11 relies on
/// the convertible's GPIO indicator; 0 = tablet.
fn is_tablet_mode() -> bool {
    unsafe { GetSystemMetrics(SM_CONVERTIBLESLATEMODE) == 0 }
}

/// Called on WM_SETTINGCHANGE (Windows sends it with lParam =
/// "ConvertibleSlateMode" when the mode changes). In automatic mode, follows
/// the mode; otherwise, only records it.
fn sync_tablet_mode() {
    let now = is_tablet_mode();
    with_state(|st| {
        if now != st.tablet {
            st.tablet = now;
            if st.settings.tablet_only {
                st.enabled = now;
            }
        }
    });
}

fn update_tray(action: NOTIFY_ICON_MESSAGE) {
    let Some((ctl, enabled, auto, tablet)) =
        with_state(|st| (st.ctl, st.enabled, st.settings.tablet_only, st.tablet))
    else {
        return;
    };
    unsafe {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = ctl;
        nid.uID = 1;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = APP_TRAY_MSG;
        let icon = load_tray_icon(if enabled { ICON_ACTIVE } else { ICON_INACTIVE });
        nid.hIcon = if icon.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { icon };
        let tip = format!(
            "SoftBezel: {}\n{} mode · {}",
            if enabled { "active (tap to disable)" } else { "inactive (tap to enable)" },
            if tablet { "Tablet" } else { "PC" },
            if auto { "automatic" } else { "manual" },
        );
        for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16().take(127)) {
            *dst = src;
        }
        Shell_NotifyIconW(action, &nid);
        // The shell keeps its own copy of the icon.
        if !icon.is_null() {
            DestroyIcon(icon);
        }
    }
}

/// Loads one of the icon resources at the small icon size for the system DPI
/// (24 px at 150 %). Null if it can't be loaded.
unsafe fn load_tray_icon(id: usize) -> HICON {
    let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem());
    let name = std::ptr::without_provenance::<u16>(id); // MAKEINTRESOURCEW
    LoadImageW(GetModuleHandleW(null()), name, IMAGE_ICON, size, size, LR_DEFAULTCOLOR)
}

fn show_menu(hwnd: HWND) {
    let Some((enabled, debug, auto, tablet)) =
        with_state(|st| (st.enabled, st.debug, st.settings.tablet_only, st.tablet))
    else {
        return;
    };
    let autostart = autostart::is_enabled();
    let version = wide(&version_label());
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let check = |b: bool| if b { MF_CHECKED } else { MF_UNCHECKED };
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, version.as_ptr());
        AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            0,
            if tablet { w!("Detected mode: tablet") } else { w!("Detected mode: PC") },
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING | check(enabled), ID_TOGGLE, w!("Active"));
        AppendMenuW(menu, MF_STRING | check(auto), ID_AUTO, w!("Only in tablet mode"));
        AppendMenuW(menu, MF_STRING | check(debug), ID_DEBUG, w!("Show zones (debug)"));
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING | check(autostart), ID_AUTOSTART, w!("Start at sign-in"));
        AppendMenuW(menu, MF_STRING, ID_EDIT_CONFIG, w!("Edit configuration…"));
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, ID_QUIT, w!("Quit"));
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null());
        // KB135788: without this, the menu doesn't always close the second time.
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

fn toggle_enabled() {
    with_state(|st| st.enabled = !st.enabled);
    apply_layout();
}

/// "Only in tablet mode": toggles and saves to the file.
fn toggle_tablet_only() {
    let Some(tablet_only) = with_state(|st| {
        st.settings.tablet_only = !st.settings.tablet_only;
        // When switching back to automatic, sync with the mode right away.
        st.enabled = !st.settings.tablet_only || st.tablet;
        st.settings.tablet_only
    }) else {
        return;
    };
    apply_layout();
    // Start from the file (not the effective settings) so that command-line
    // overrides are never written to it.
    let saved = config::load().and_then(|file| config::save(&Settings { tablet_only, ..file }));
    match saved {
        // Our own write must not trigger a reload.
        Ok(()) => drop(with_state(|st| st.config_mtime = config::mtime())),
        Err(e) => error_box(&e),
    }
}

fn edit_config() {
    // load() creates the file if it doesn't exist yet. If it is invalid, open
    // it anyway: that's precisely how to fix it.
    let _ = config::load();
    let path = wide(&config::path().to_string_lossy());
    let r = unsafe { ShellExecuteW(null_mut(), w!("open"), path.as_ptr(), null(), null(), SW_SHOWNORMAL) };
    // ShellExecute returns a value > 32 on success.
    if (r as isize) <= 32 {
        // No application associated with .ini files: fall back to Notepad.
        unsafe { ShellExecuteW(null_mut(), w!("open"), w!("notepad.exe"), path.as_ptr(), null(), SW_SHOWNORMAL) };
    }
}

unsafe extern "system" fn band_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // Never steal focus from the current application.
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        PTR_ACTIVATE => PTR_PA_NOACTIVATE,
        // Absorb all pointer events: since they are not passed to
        // DefWindowProc, Windows doesn't convert them to mouse messages.
        PTR_DOWN | PTR_UPDATE | PTR_UP | PTR_ENTER | PTR_LEAVE | PTR_CAPTURECHANGED => 0,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let debug = with_state(|st| st.debug).unwrap_or(false);
            // COLORREF = 0x00BBGGRR: red in debug mode, black otherwise.
            let brush = CreateSolidBrush(if debug { 0x0000_00FF } else { 0 });
            FillRect(hdc, &ps.rcPaint, brush);
            DeleteObject(brush as HGDIOBJ);
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn ctl_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let taskbar_created = with_state(|st| st.taskbar_created).unwrap_or(0);
    match msg {
        APP_TRAY_MSG => {
            match lparam as u32 {
                WM_LBUTTONUP => toggle_enabled(),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                ID_TOGGLE => toggle_enabled(),
                ID_AUTO => toggle_tablet_only(),
                ID_DEBUG => {
                    with_state(|st| st.debug = !st.debug);
                    apply_layout();
                }
                ID_AUTOSTART => {
                    if let Err(e) = autostart::set(!autostart::is_enabled()) {
                        error_box(&e);
                    }
                }
                ID_EDIT_CONFIG => edit_config(),
                ID_QUIT => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        // Screen rotation, resolution or scale change,
        // + switch between tablet and PC mode (WM_SETTINGCHANGE "ConvertibleSlateMode").
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
            sync_tablet_mode();
            apply_layout();
            0
        }
        WM_TIMER if wparam == TIMER_TICK => {
            reload_config_if_changed();
            reassert_topmost();
            0
        }
        WM_DESTROY => {
            update_tray(NIM_DELETE);
            PostQuitMessage(0);
            0
        }
        // Explorer restarted: recreate the icon.
        m if m != 0 && m == taskbar_created => {
            update_tray(NIM_ADD);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Disables touch visual feedback (contact circles, press and hold…) on the bands.
fn disable_touch_feedback(hwnd: HWND) {
    let off: BOOL = 0;
    let kinds: [FEEDBACK_TYPE; 5] = [
        FEEDBACK_TOUCH_CONTACTVISUALIZATION,
        FEEDBACK_TOUCH_TAP,
        FEEDBACK_TOUCH_PRESSANDHOLD,
        FEEDBACK_TOUCH_RIGHTTAP,
        FEEDBACK_GESTURE_PRESSANDTAP,
    ];
    for k in kinds {
        unsafe {
            SetWindowFeedbackSetting(
                hwnd,
                k,
                0,
                std::mem::size_of::<BOOL>() as u32,
                &off as *const BOOL as *const c_void,
            );
        }
    }
}

fn main() {
    let (settings, debug) = match load_settings() {
        Ok(c) => c,
        Err(e) => return error_box(&e),
    };
    // Timestamp taken after loading, which may have created the file:
    // otherwise it would be reloaded on the first tick.
    let config_mtime = config::mtime();

    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // Single instance.
        let mutex = CreateMutexW(null(), 1, w!("Local\\SoftBezel.SingleInstance"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Release our handle before the (blocking) message box: otherwise
            // the mutex outlives the first instance and blocks the next launch.
            CloseHandle(mutex);
            return error_box("SoftBezel is already running (see the icon in the notification area).");
        }

        let hinst = GetModuleHandleW(null());

        let mut band_class: WNDCLASSW = std::mem::zeroed();
        band_class.lpfnWndProc = Some(band_proc);
        band_class.hInstance = hinst;
        band_class.lpszClassName = w!("SoftBezelBand");
        band_class.hCursor = LoadCursorW(null_mut(), IDC_ARROW);

        let mut ctl_class: WNDCLASSW = std::mem::zeroed();
        ctl_class.lpfnWndProc = Some(ctl_proc);
        ctl_class.hInstance = hinst;
        ctl_class.lpszClassName = w!("SoftBezelCtl");

        RegisterClassW(&band_class);
        RegisterClassW(&ctl_class);

        let ctl = CreateWindowExW(
            0, w!("SoftBezelCtl"), w!("SoftBezel"), WS_OVERLAPPED,
            0, 0, 0, 0, null_mut(), null_mut(), hinst, null(),
        );
        if ctl.is_null() {
            return error_box("Cannot create the control window.");
        }

        let mut bands: [HWND; 4] = [null_mut(); 4];
        for b in bands.iter_mut() {
            *b = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("SoftBezelBand"), w!(""), WS_POPUP,
                0, 0, 0, 0, null_mut(), null_mut(), hinst, null(),
            );
            if b.is_null() {
                return error_box("Cannot create a band window.");
            }
            disable_touch_feedback(*b);
        }

        let tablet = is_tablet_mode();
        STATE.with(|s| {
            *s.borrow_mut() = Some(State {
                settings,
                debug,
                enabled: !settings.tablet_only || tablet,
                tablet,
                config_mtime,
                bands,
                ctl,
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            })
        });

        update_tray(NIM_ADD);
        apply_layout();
        SetTimer(ctl, TIMER_TICK, 2000, None);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
