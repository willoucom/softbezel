//! Compiles the icon resources (`assets/logo/*.ico`) into the executable,
//! without any build dependency: `rc.exe` from the Windows SDK with MSVC,
//! `windres` (MinGW) with GNU.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Resource ID = position + 1, as used by `src/main.rs`. The lowest ID is
/// also the executable's icon in Explorer.
const ICONS: [&str; 2] = ["softbezel.ico", "softbezel-disabled.ico"];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for icon in ICONS {
        println!("cargo:rerun-if-changed=assets/logo/{icon}");
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    let mut rc = String::new();
    for (i, icon) in ICONS.iter().enumerate() {
        let path = manifest_dir.join("assets").join("logo").join(icon);
        let path = path.display().to_string().replace('\\', "\\\\");
        rc += &format!("{} ICON \"{path}\"\n", i + 1);
    }
    let rc_path = out_dir.join("resources.rc");
    std::fs::write(&rc_path, rc).expect("cannot write resources.rc");

    let compiled = if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let res = out_dir.join("resources.res");
        run(Command::new(find_rc()).arg("/nologo").arg("/fo").arg(&res).arg(&rc_path));
        res
    } else {
        let obj = out_dir.join("resources.o");
        let windres = env::var("WINDRES").unwrap_or_else(|_| "windres".to_string());
        run(Command::new(windres).args(["-O", "coff", "-i"]).arg(&rc_path).arg("-o").arg(&obj));
        obj
    };
    // Executable only: the test harnesses don't need the icons.
    println!("cargo:rustc-link-arg-bins={}", compiled.display());
}

/// `rc.exe` from PATH (developer prompt), or else from the newest Windows SDK.
fn find_rc() -> PathBuf {
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return PathBuf::from("rc.exe");
    }
    let program_files =
        env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".to_string());
    let bin = Path::new(&program_files).join("Windows Kits").join("10").join("bin");
    let version = |p: &Path| -> Vec<u32> {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        name.split('.').map(|n| n.parse().unwrap_or(0)).collect()
    };
    let mut sdks: Vec<PathBuf> = std::fs::read_dir(&bin)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("x64").join("rc.exe").is_file())
        .collect();
    sdks.sort_by_key(|p| version(p));
    match sdks.pop() {
        Some(sdk) => sdk.join("x64").join("rc.exe"),
        None => panic!("rc.exe not found in {}: install the Windows SDK", bin.display()),
    }
}

fn run(cmd: &mut Command) {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let status = cmd.status().unwrap_or_else(|e| panic!("cannot run {program}: {e}"));
    assert!(status.success(), "{program} failed ({status})");
}
