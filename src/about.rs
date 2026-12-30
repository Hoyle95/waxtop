use crate::{panel::*, tray};
use std::cell::Cell;
use windows::{core::*, Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
}};

const EMAIL: usize = 10;
const SUPPORT: usize = 11;
const CLOSE: usize = 2;

const SIZE: [f64; 2] = [320., 372.];
const LOGO: [f64; 3] = [112., 26., 96.];
const NAME: [f64; 4] = [20., 130., 300., 166.];
const VERSION: [f64; 4] = [20., 166., 300., 188.];
const WORDS: [f64; 4] = [28., 210., 292., 254.];
const BUTTONS: [(usize, PCWSTR, [f64; 4]); 2] = [
    (EMAIL, w!("Email me here"), [40., 266., 280., 302.]),
    (SUPPORT, w!("Support the developer"), [40., 310., 280., 346.]),
];

#[derive(Clone, Copy)]
struct State { window: HWND, scale: f64, name: HFONT, words: HFONT, logo: HICON }

thread_local!(static STATE: Cell<Option<State>> = const { Cell::new(None) });

impl State {
    unsafe fn new(window: HWND, scale: f64) -> Self {
        let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let size = (LOGO[2] * scale) as i32;
        let logo = LoadIconWithScaleDown(Some(instance), PCWSTR(1 as *const u16), size, size).unwrap_or_default();
        State { window, scale, name: font(26. * scale, 600), words: font(14. * scale, 400), logo }
    }

    unsafe fn free(&self) {
        let _ = DeleteObject(self.name.into());
        let _ = DeleteObject(self.words.into());
        let _ = DestroyIcon(self.logo);
    }

    fn area(&self, [left, top, right, bottom]: [f64; 4]) -> RECT {
        let at = |v: f64| (v * self.scale).round() as i32;
        RECT { left: at(left), top: at(top), right: at(right), bottom: at(bottom) }
    }

    unsafe fn arrange(&self) {
        for (id, _, area) in BUTTONS {
            let Ok(button) = GetDlgItem(Some(self.window), id as i32) else { continue };
            let area = self.area(area);
            let _ = MoveWindow(button, area.left, area.top, area.right - area.left, area.bottom - area.top, true);
        }
    }

    unsafe fn write(&self, to: HDC, text: &str, font: HFONT, colour: [f64; 3], area: [f64; 4]) {
        let mut text: Vec<u16> = text.encode_utf16().collect();
        let old = SelectObject(to, font.into());
        SetTextColor(to, COLORREF(bgr(colour)));
        DrawTextW(to, &mut text, &mut self.area(area), DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
        SelectObject(to, old);
    }

    unsafe fn paint(&self) {
        let mut about = PAINTSTRUCT::default();
        let to = BeginPaint(self.window, &mut about);
        let mut area = RECT::default();
        let _ = GetClientRect(self.window, &mut area);
        let picture = Picture::new(area, self.scale, THEME.back);
        picture.show(to, 0, 0);
        let logo = self.area([LOGO[0], LOGO[1], LOGO[0] + LOGO[2], LOGO[1] + LOGO[2]]);
        let _ = DrawIconEx(to, logo.left, logo.top, self.logo, logo.right - logo.left, logo.bottom - logo.top, 0, None, DI_NORMAL);
        SetBkMode(to, TRANSPARENT);
        let quiet = THEME.text.map(|v| v * 0.72);
        self.write(to, "Waxtop", self.name, THEME.text, NAME);
        self.write(to, concat!("Version ", env!("CARGO_PKG_VERSION")), self.words, quiet, VERSION);
        self.write(to, "Got feedback, a bug report\nor want to say hi?", self.words, THEME.text, WORDS);
        let _ = EndPaint(self.window, &about);
    }
}

pub unsafe fn takes(message: &MSG) -> bool { STATE.get().is_some_and(|s| IsDialogMessageW(s.window, message).as_bool()) }

pub unsafe fn open() {
    if let Some(s) = STATE.get() { let _ = SetForegroundWindow(s.window); return; }
    let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    let class = w!("WaxtopAbout");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), hIcon: tray::icon(32), ..Default::default() });
    let (place, scale) = place(SIZE);
    let Ok(window) = CreateWindowExW(Default::default(), class, w!("About Waxtop"), STYLE, place.left, place.top, place.right - place.left, place.bottom - place.top, None, None, Some(instance), None) else { return };
    darken(window);
    for (id, text, _) in BUTTONS {
        let _ = CreateWindowExW(Default::default(), w!("BUTTON"), text, WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32), 0, 0, 0, 0, Some(window), Some(HMENU(id as *mut _)), Some(instance), None);
    }
    let state = State::new(window, scale);
    STATE.set(Some(state));
    state.arrange();
    let _ = ShowWindow(window, SW_SHOW);
    let _ = SetForegroundWindow(window);
}

unsafe extern "system" fn proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(s) = STATE.get().filter(|s| s.window == window) else { return DefWindowProcW(window, message, w, l) };
    let visit = |page: PCWSTR| { ShellExecuteW(Some(window), w!("open"), page, None, None, SW_SHOWNORMAL); };
    match message {
        WM_PAINT => s.paint(),
        WM_ERASEBKGND => return LRESULT(1),
        WM_DRAWITEM => {
            let item = &*(l.0 as *const DRAWITEMSTRUCT);
            paint_button(item, s.scale, s.words, item.CtlID as usize == EMAIL);
        }
        WM_COMMAND => match (w.0 & 0xffff, (w.0 >> 16) as u32) {
            (EMAIL, BN_CLICKED) => visit(w!("https://matthoyle.me/#contact")),
            (SUPPORT, BN_CLICKED) => visit(w!("https://ko-fi.com/matthoyle95")),
            (CLOSE, BN_CLICKED) => { let _ = DestroyWindow(window); }
            _ => {}
        },
        WM_DPICHANGED => {
            s.free();
            let new = State::new(window, (w.0 & 0xffff) as f64 / 96.);
            STATE.set(Some(new));
            let to = &*(l.0 as *const RECT);
            let _ = SetWindowPos(window, None, to.left, to.top, to.right - to.left, to.bottom - to.top, SWP_NOZORDER | SWP_NOACTIVATE);
            new.arrange();
            let _ = InvalidateRect(Some(window), None, false);
        }
        WM_DESTROY => {
            STATE.set(None);
            s.free();
        }
        _ => return DefWindowProcW(window, message, w, l),
    }
    LRESULT(0)
}
