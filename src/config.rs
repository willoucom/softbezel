//! Configuration: the `%APPDATA%\SoftBezel\config.ini` file, overridden for
//! the session by command-line arguments.
//!
//! The file is the source of truth: it is created with default values on
//! first launch, reloaded automatically when it changes, and it is what the
//! future settings panel will write.

use std::path::PathBuf;
use std::time::SystemTime;

/// Maximum accepted width for a band or the corner margin (px).
const MAX_PX: i32 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Band widths in physical pixels (0 = no band).
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
    /// Area left free at the top of the side bands (px); None = automatic.
    pub corner: Option<i32>,
    /// Active only in tablet mode.
    pub tablet_only: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { left: 60, right: 60, top: 0, bottom: 0, corner: None, tablet_only: true }
    }
}

pub fn path() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| {
        // Unlikely: next to the executable.
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(PathBuf::from))
            .unwrap_or_default()
    });
    base.join("SoftBezel").join("config.ini")
}

/// Last modification time of the file, used to detect changes.
pub fn mtime() -> Option<SystemTime> {
    std::fs::metadata(path()).and_then(|m| m.modified()).ok()
}

/// Reads the file; if it does not exist, creates it with default values.
pub fn load() -> Result<Settings, String> {
    let p = path();
    match std::fs::read_to_string(&p) {
        Ok(text) => parse(&text).map_err(|e| format!("{}\n{e}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let s = Settings::default();
            // A write failure is not fatal: we run with the defaults.
            let _ = save(&s);
            Ok(s)
        }
        Err(e) => Err(format!("{}\n{e}", p.display())),
    }
}

pub fn save(s: &Settings) -> Result<(), String> {
    let p = path();
    let write = || -> std::io::Result<()> {
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&p, to_text(s))
    };
    write().map_err(|e| format!("Cannot write {}:\n{e}", p.display()))
}

fn px(v: &str) -> Option<i32> {
    v.parse::<i32>().ok().filter(|n| (0..=MAX_PX).contains(n))
}

fn boolean(v: &str) -> Option<bool> {
    match v.to_ascii_lowercase().as_str() {
        "true" | "yes" | "1" => Some(true),
        "false" | "no" | "0" => Some(false),
        _ => None,
    }
}

/// `key = value` format, one per line; `#` or `;` at the start of a line for
/// a comment. Missing keys keep their default value.
pub fn parse(text: &str) -> Result<Settings, String> {
    let mut s = Settings::default();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with('[') {
            continue;
        }
        let err = |msg: &str| format!("line {}: {msg}\n    {}", n + 1, raw.trim());
        let (key, val) = line.split_once('=').ok_or_else(|| err("expected \"key = value\""))?;
        let (key, val) = (key.trim().to_ascii_lowercase(), val.trim());
        let bad_px = || err(&format!("invalid value (0 to {MAX_PX} px)"));
        match key.as_str() {
            "left" => s.left = px(val).ok_or_else(bad_px)?,
            "right" => s.right = px(val).ok_or_else(bad_px)?,
            "top" => s.top = px(val).ok_or_else(bad_px)?,
            "bottom" => s.bottom = px(val).ok_or_else(bad_px)?,
            "corner" if val.eq_ignore_ascii_case("auto") => s.corner = None,
            "corner" => s.corner = Some(px(val).ok_or_else(|| err(&format!("invalid value (auto, or 0 to {MAX_PX} px)")))?),
            "tablet_only" => s.tablet_only = boolean(val).ok_or_else(|| err("invalid value (true or false)"))?,
            _ => return Err(err("unknown key")),
        }
    }
    Ok(s)
}

pub fn to_text(s: &Settings) -> String {
    let corner = s.corner.map_or("auto".to_string(), |c| c.to_string());
    [
        "# SoftBezel configuration: reloaded automatically every time it is saved.".to_string(),
        String::new(),
        format!("# Band widths in physical pixels (0 = no band, max {MAX_PX})."),
        format!("left = {}", s.left),
        format!("right = {}", s.right),
        format!("top = {}", s.top),
        format!("bottom = {}", s.bottom),
        String::new(),
        "# Height left free at the top of the left and right bands (close buttons,".to_string(),
        "# tabs), in physical pixels. auto = 48 logical px (72 px at 150%).".to_string(),
        format!("corner = {corner}"),
        String::new(),
        "# true: bands active only in tablet mode; false: always active.".to_string(),
        format!("tablet_only = {}", s.tablet_only),
        String::new(),
    ]
    .join("\r\n")
}

pub const USAGE: &str = "Usage: softbezel [--left N] [--right N] [--top N] [--bottom N] [--all N] \
[--corner N] [--always] [--debug]\n\nWithout arguments, settings come from %APPDATA%\\SoftBezel\\config.ini.";

/// Applies command-line arguments on top of `s`. Also returns the --debug
/// flag. As soon as one edge is given, the edges not mentioned are set to 0
/// (`--left 70` = left only).
pub fn apply_args(mut s: Settings, args: impl IntoIterator<Item = String>) -> Result<(Settings, bool), String> {
    let mut debug = false;
    let mut edges: [Option<i32>; 4] = [None; 4]; // left, right, top, bottom
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        let mut num = |name: &str| -> Result<i32, String> {
            let v = args.next().ok_or(format!("{name} expects a value in pixels"))?;
            px(&v).ok_or(format!("invalid value for {name} (0 to {MAX_PX})"))
        };
        match a.as_str() {
            "--left" => edges[0] = Some(num("--left")?),
            "--right" => edges[1] = Some(num("--right")?),
            "--top" => edges[2] = Some(num("--top")?),
            "--bottom" => edges[3] = Some(num("--bottom")?),
            "--all" => edges = [Some(num("--all")?); 4],
            "--corner" => s.corner = Some(num("--corner")?),
            "--always" => s.tablet_only = false,
            "--debug" => debug = true,
            other => return Err(format!("unknown argument: {other}\n\n{USAGE}")),
        }
    }
    if edges.iter().any(Option::is_some) {
        let [l, r, t, b] = edges.map(|e| e.unwrap_or(0));
        (s.left, s.right, s.top, s.bottom) = (l, r, t, b);
    }
    Ok((s, debug))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &str) -> Vec<String> {
        a.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn empty_file_gives_defaults() {
        assert_eq!(parse("").unwrap(), Settings::default());
    }

    #[test]
    fn roundtrip() {
        let s = Settings { left: 70, right: 0, top: 5, bottom: 1000, corner: Some(90), tablet_only: false };
        assert_eq!(parse(&to_text(&s)).unwrap(), s);
        assert_eq!(parse(&to_text(&Settings::default())).unwrap(), Settings::default());
    }

    #[test]
    fn comments_bom_case_and_spaces() {
        let s = parse("\u{feff}# c\n; c\n[SoftBezel]\n  LEFT=10  \nCorner = AUTO\ntablet_only = no\n").unwrap();
        assert_eq!((s.left, s.right, s.corner, s.tablet_only), (10, 60, None, false));
    }

    #[test]
    fn errors_name_the_line() {
        assert!(parse("left = 10\nright = -1").unwrap_err().starts_with("line 2"));
        assert!(parse("left = 1001").is_err());
        assert!(parse("width = 10").unwrap_err().contains("unknown key"));
        assert!(parse("left 10").is_err());
        assert!(parse("tablet_only = maybe").is_err());
    }

    #[test]
    fn args_override_file() {
        let base = Settings { corner: Some(50), ..Settings::default() };
        let (s, debug) = apply_args(base, args("")).unwrap();
        assert_eq!((s, debug), (base, false));

        // A single edge given: the others are set to 0.
        let (s, _) = apply_args(base, args("--left 70")).unwrap();
        assert_eq!((s.left, s.right, s.top, s.bottom), (70, 0, 0, 0));

        let (s, debug) = apply_args(base, args("--all 40 --right 10 --always --debug --corner 0")).unwrap();
        assert_eq!((s.left, s.right, s.top, s.bottom, s.corner), (40, 10, 40, 40, Some(0)));
        assert!(!s.tablet_only && debug);

        assert!(apply_args(base, args("--left")).is_err());
        assert!(apply_args(base, args("--left 2000")).is_err());
        assert!(apply_args(base, args("--wat")).is_err());
    }
}
