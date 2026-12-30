use crate::{about, picker, settings};
use std::{cell::Cell, mem::size_of, sync::atomic::Ordering::Relaxed};
use windows::{core::*, Win32::{Foundation::*, Graphics::Gdi::*, System::{LibraryLoader::GetModuleHandleW, Threading::SetEvent}, UI::{Shell::*, WindowsAndMessaging::*}}};

pub const CLASS: PCWSTR = w!("WaxtopTray");
const ICON: u32 = WM_APP + 1;
pub const ALREADY: u32 = WM_APP + 2;

const PAUSE: usize = 1;
const CHANGING: usize = 2;
const SINGLE: usize = 3;
const STARTUP: usize = 4;
const EXIT: usize = 5;
const ABOUT: usize = 6;
const FOLLOW: usize = 7;
const LIGHT: usize = 8;
const DARK: usize = 9;

thread_local! {
    static QUIT: Cell<HANDLE> = Cell::new(Default::default());
    static RESTARTED: Cell<u32> = const { Cell::new(0) };
}

pub fn run(quit: HANDLE) {
    unsafe {
        QUIT.set(quit);
        RESTARTED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: CLASS, ..Default::default() });
        let Ok(window) = CreateWindowExW(Default::default(), CLASS, w!("Waxtop"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None) else { return };
        add(window);
        if settings::first_time() { tell(window, "Waxtop is running", "Click this icon to change the colour, pause or exit. Click, drag and throw the wax on your desktop."); }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if picker::takes(&message) || about::takes(&message) { continue; }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn data(window: HWND) -> NOTIFYICONDATAW { NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, ..Default::default() } }

fn wide<const N: usize>(text: &str) -> [u16; N] {
    let mut all = [0; N];
    for (to, c) in all[..N - 1].iter_mut().zip(text.encode_utf16()) { *to = c; }
    all
}

fn tip(data: &mut NOTIFYICONDATAW) {
    data.uFlags = data.uFlags | NIF_TIP | NIF_SHOWTIP;
    data.szTip = wide(if settings::PAUSED.load(Relaxed) { "Waxtop (paused)" } else { "Waxtop" });
}

unsafe fn add(window: HWND) {
    let mut data = data(window);
    data.uFlags = NIF_ICON | NIF_MESSAGE;
    data.uCallbackMessage = ICON;
    data.hIcon = icon(GetSystemMetrics(SM_CXSMICON));
    tip(&mut data);
    let _ = Shell_NotifyIconW(NIM_ADD, &data);
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
}

pub unsafe fn icon(size: i32) -> HICON {
    let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    LoadImageW(Some(instance), PCWSTR(1 as *const u16), IMAGE_ICON, size, size, LR_SHARED).map(|h| HICON(h.0)).unwrap_or_default()
}

unsafe fn tell(window: HWND, title: &str, text: &str) {
    let mut data = data(window);
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = NIIF_USER;
    data.szInfoTitle = wide(title);
    data.szInfo = wide(text);
    let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
}

unsafe fn menu(window: HWND, x: i32, y: i32) {
    let (Ok(menu), Ok(colours), Ok(backgrounds)) = (CreatePopupMenu(), CreatePopupMenu(), CreatePopupMenu()) else { return };
    let ticked = |on: bool| if on { MF_CHECKED } else { MF_UNCHECKED };
    let single = settings::single().is_some();
    let _ = AppendMenuW(colours, MF_STRING, CHANGING, w!("Slowly change through every colour"));
    let _ = AppendMenuW(colours, MF_STRING, SINGLE, w!("One colour..."));
    let _ = CheckMenuRadioItem(colours, CHANGING as u32, SINGLE as u32, if single { SINGLE } else { CHANGING } as u32, MF_BYCOMMAND.0);
    let _ = AppendMenuW(menu, MF_POPUP, colours.0 as usize, w!("Colour"));
    for (item, text) in [(FOLLOW, w!("Follow Windows")), (LIGHT, w!("Light")), (DARK, w!("Dark"))] { let _ = AppendMenuW(backgrounds, MF_STRING, item, text); }
    let used = match settings::light() { None => FOLLOW, Some(true) => LIGHT, Some(false) => DARK };
    let _ = CheckMenuRadioItem(backgrounds, FOLLOW as u32, DARK as u32, used as u32, MF_BYCOMMAND.0);
    let _ = AppendMenuW(menu, MF_POPUP, backgrounds.0 as usize, w!("Background"));
    let _ = AppendMenuW(menu, MF_STRING, PAUSE, if settings::PAUSED.load(Relaxed) { w!("Resume") } else { w!("Pause") });
    let _ = AppendMenuW(menu, MF_STRING | ticked(settings::starts_with_windows()), STARTUP, w!("Start with Windows"));
    let _ = AppendMenuW(menu, MF_STRING, ABOUT, w!("About Waxtop"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(menu, MF_STRING, EXIT, w!("Exit"));
    let _ = SetForegroundWindow(window);
    let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST), &mut about);
    let (all, free) = (about.rcMonitor, about.rcWork);
    let across = if x > (all.left + all.right) / 2 { TPM_RIGHTALIGN } else { TPM_LEFTALIGN };
    let down = if y > (all.top + all.bottom) / 2 { TPM_BOTTOMALIGN } else { TPM_TOPALIGN };
    let (x, y) = (x.clamp(free.left, free.right), y.clamp(free.top, free.bottom));
    let chosen = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | across | down).0, x, y, window, None);
    let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);
    choose(window, chosen.0 as usize);
}

unsafe fn choose(window: HWND, item: usize) {
    match item {
        PAUSE => {
            settings::PAUSED.fetch_xor(true, Relaxed);
            settings::wake();
            let mut data = data(window);
            tip(&mut data);
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
        CHANGING => settings::use_changing(),
        SINGLE => picker::open(),
        ABOUT => about::open(),
        FOLLOW => settings::use_light(None),
        LIGHT => settings::use_light(Some(true)),
        DARK => settings::use_light(Some(false)),
        STARTUP => {
            if let Err(e) = settings::start_with_windows(!settings::starts_with_windows()) { tell(window, "That could not be changed", &e.message()); }
        }
        EXIT => { let _ = SetEvent(QUIT.get()); }
        _ => {}
    }
}

unsafe extern "system" fn proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        ICON => {
            let (x, y) = ((w.0 & 0xffff) as i16 as i32, (w.0 >> 16 & 0xffff) as i16 as i32);
            if matches!((l.0 & 0xffff) as u32, WM_CONTEXTMENU | NIN_SELECT | NIN_KEYSELECT) { menu(window, x, y); }
        }
        WM_COMMAND => choose(window, w.0 & 0xffff),
        ALREADY => tell(window, "Waxtop is already running", "Click this icon to change the colour, pause or exit."),
        WM_DESTROY => {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data(window));
            PostQuitMessage(0);
        }
        _ if message == RESTARTED.get() && message != 0 => { add(window); settings::wake(); }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => { settings::wake(); return DefWindowProcW(window, message, w, l); }
        _ => return DefWindowProcW(window, message, w, l),
    }
    LRESULT(0)
}
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
