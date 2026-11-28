//! Start at sign-in: `SoftBezel` value under
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (no administrator
//! rights needed). The registered command has no arguments: settings come
//! from the configuration file.

use std::ptr::null_mut;

use windows_sys::w;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};

const RUN_KEY: windows_sys::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE: windows_sys::core::PCWSTR = w!("SoftBezel");

fn command() -> Option<String> {
    std::env::current_exe().ok().map(|p| format!("\"{}\"", p.display()))
}

fn registered() -> Option<String> {
    unsafe {
        let mut size: u32 = 0;
        if RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE, RRF_RT_REG_SZ, null_mut(), null_mut(), &mut size)
            != ERROR_SUCCESS
        {
            return None;
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2)];
        if RegGetValueW(
            HKEY_CURRENT_USER, RUN_KEY, VALUE, RRF_RT_REG_SZ, null_mut(),
            buf.as_mut_ptr().cast(), &mut size,
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

/// True only if the entry points to *this* executable: an entry left behind
/// by an old copy elsewhere shows as unchecked, and checking it replaces it.
pub fn is_enabled() -> bool {
    match (registered(), command()) {
        (Some(r), Some(c)) => r.eq_ignore_ascii_case(&c),
        _ => false,
    }
}

pub fn set(enable: bool) -> Result<(), String> {
    let err = if enable {
        let cmd = command().ok_or("Executable path not found.")?;
        let data: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER, RUN_KEY, VALUE, REG_SZ,
                data.as_ptr().cast(), (data.len() * 2) as u32,
            )
        }
    } else {
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE) } {
            2 => ERROR_SUCCESS, // ERROR_FILE_NOT_FOUND: already absent
            e => e,
        }
    };
    if err == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("Cannot change the start-at-sign-in setting (error {err})."))
    }
}
