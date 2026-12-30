use crate::colour::{self, Rgb};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use windows::{core::*, Win32::{Foundation::*, System::{Registry::*, Threading::SetEvent}}};

const KEY: PCWSTR = w!("Software\\Waxtop");
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const NAME: PCWSTR = w!("Waxtop");
const SINGLE: u32 = 1 << 24;

pub static PAUSED: AtomicBool = AtomicBool::new(false);
static COLOUR: AtomicU32 = AtomicU32::new(0xff4d2e);
pub static WAKE: AtomicUsize = AtomicUsize::new(0);
static TRYING: AtomicU32 = AtomicU32::new(0);
static BACKGROUND: AtomicU32 = AtomicU32::new(0);

fn read(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut value as *mut _ as *mut _), Some(&mut size)) }.is_ok().then_some(value)
}

fn write(name: PCWSTR, value: u32) {
    unsafe { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, KEY, name, REG_DWORD.0, Some(&value as *const _ as *const _), 4); }
}

pub fn load() {
    if let Some(c) = read(KEY, w!("Colour")) { COLOUR.store(c & 0x1ff_ffff, Relaxed); }
    if let Some(b) = read(KEY, w!("Background")) { BACKGROUND.store(b, Relaxed); }
}

pub fn light() -> Option<bool> { match BACKGROUND.load(Relaxed) { 1 => Some(true), 2 => Some(false), _ => None } }
pub fn use_light(light: Option<bool>) {
    let b = match light { None => 0, Some(true) => 1, Some(false) => 2 };
    BACKGROUND.store(b, Relaxed);
    write(w!("Background"), b);
    wake();
}

pub fn single() -> Option<Rgb> {
    [&TRYING, &COLOUR].iter().map(|c| c.load(Relaxed)).find(|c| c & SINGLE != 0).map(colour::unpack)
}

pub fn try_out(c: Option<Rgb>) { TRYING.store(c.map_or(0, |c| colour::pack(c) | SINGLE), Relaxed); wake() }
pub fn wake() { unsafe { let _ = SetEvent(HANDLE(WAKE.load(Relaxed) as *mut _)); } }
pub fn trying() -> bool { TRYING.load(Relaxed) != 0 }

pub fn picked() -> Rgb { colour::unpack(COLOUR.load(Relaxed)) }

pub fn use_single(c: Rgb, keep: bool) { set(colour::pack(c) | SINGLE, keep) }
pub fn use_changing() { try_out(None); set(COLOUR.load(Relaxed) & !SINGLE, true) }
fn set(c: u32, keep: bool) { COLOUR.store(c, Relaxed); wake(); if keep { write(w!("Colour"), c); } }

pub fn first_time() -> bool {
    let first = read(KEY, w!("Welcomed")).is_none();
    if first { write(w!("Welcomed"), 1); }
    first
}

pub fn starts_with_windows() -> bool {
    unsafe {
        let mut state = [0u8; 12];
        let mut size = 12u32;
        let off = RegGetValueW(HKEY_CURRENT_USER, APPROVED, NAME, RRF_RT_REG_BINARY, None, Some(state.as_mut_ptr() as *mut _), Some(&mut size)).is_ok() && state[0] & 1 == 1;
        !off && RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None).is_ok()
    }
}

pub fn start_with_windows(on: bool) -> Result<()> {
    unsafe {
        if on {
            let path = std::env::current_exe().map_err(|e| Error::new(E_FAIL, e.to_string()))?;
            let command: Vec<u16> = format!("\"{}\"\0", path.display()).encode_utf16().collect();
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME);
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(command.as_ptr() as *const _), command.len() as u32 * 2).ok()
        } else {
            match RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) { ERROR_FILE_NOT_FOUND => Ok(()), result => result.ok() }
        }
    }
}
