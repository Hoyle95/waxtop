use crate::{colour::{self, Rgb}, settings, tray};
use std::{cell::Cell, f64::consts::TAU, mem::size_of};
use windows::{core::*, Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
}};

const APPLY: usize = 1;
const CLOSE: usize = 2;
const CODE: usize = 3;

const SIZE: [f64; 2] = [300., 432.];
const WHEEL: [f64; 3] = [150., 144., 118.];
const BAR: [f64; 4] = [32., 286., 268., 300.];
const SWATCH: [f64; 4] = [32., 322., 144., 354.];
const FIELD: [f64; 4] = [156., 322., 268., 354.];
const BUTTONS: [[f64; 4]; 2] = [[32., 376., 144., 410.], [156., 376., 268., 410.]];

#[derive(Clone, Copy, PartialEq)]
enum Part { Wheel, Bar }

#[derive(Clone, Copy)]
struct State { window: HWND, code: HWND, font: HFONT, back: HBRUSH, scale: f64, hue: f64, strength: f64, bright: f64, drag: Option<Part>, typing: bool }

thread_local!(static STATE: Cell<Option<State>> = const { Cell::new(None) });

struct Theme { back: Rgb, field: Rgb, line: Rgb, text: Rgb }
const THEME: Theme = Theme { back: [0.11, 0.10, 0.13], field: [0.18, 0.165, 0.205], line: [0.34, 0.32, 0.38], text: [0.95, 0.94, 0.96] };

impl State {
    fn colour(&self) -> Rgb { colour::from_wheel(self.hue, self.strength, self.bright) }
}

fn change(edit: impl FnOnce(&mut State)) -> Option<State> {
    let mut state = STATE.get()?;
    edit(&mut state);
    STATE.set(Some(state));
    Some(state)
}

pub unsafe fn takes(message: &MSG) -> bool { STATE.get().is_some_and(|s| IsDialogMessageW(s.window, message).as_bool()) }

pub unsafe fn open() {
    if let Some(s) = STATE.get() { let _ = SetForegroundWindow(s.window); return; }
    let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    let class = w!("WaxtopColour");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), hIcon: tray::icon(32), ..Default::default() });

    let mut at = POINT::default();
    let _ = GetCursorPos(&mut at);
    let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
    let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(monitor, &mut about);
    let (mut dpi, mut same) = (96, 96);
    let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
    let scale = dpi as f64 / 96.;
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let mut area = RECT { left: 0, top: 0, right: (SIZE[0] * scale) as i32, bottom: (SIZE[1] * scale) as i32 };
    let _ = AdjustWindowRectExForDpi(&mut area, style, false, Default::default(), dpi);
    let (width, height, gap) = (area.right - area.left, area.bottom - area.top, (12. * scale) as i32);
    let Ok(window) = CreateWindowExW(Default::default(), class, w!("Waxtop colour"), style, about.rcWork.right - width - gap, about.rcWork.bottom - height - gap, width, height, None, None, Some(instance), None) else { return };
    let dark = BOOL::from(true);
    for dark_title in [DWMWINDOWATTRIBUTE(19), DWMWA_USE_IMMERSIVE_DARK_MODE] { let _ = DwmSetWindowAttribute(window, dark_title, &dark as *const _ as *const _, 4); }
    let caption = COLORREF(bgr(THEME.back));
    let _ = DwmSetWindowAttribute(window, DWMWA_CAPTION_COLOR, &caption as *const _ as *const _, 4);

    let child = |class: PCWSTR, text: PCWSTR, style: i32, id: usize| CreateWindowExW(Default::default(), class, text, WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(style as u32), 0, 0, 0, 0, Some(window), Some(HMENU(id as *mut _)), Some(instance), None).unwrap_or_default();
    let code = child(w!("EDIT"), w!(""), ES_CENTER | ES_UPPERCASE, CODE);
    SendMessageW(code, EM_SETLIMITTEXT, Some(WPARAM(7)), None);
    child(w!("BUTTON"), w!("Apply"), BS_OWNERDRAW, APPLY);
    child(w!("BUTTON"), w!("Close"), BS_OWNERDRAW, CLOSE);

    let [hue, strength, bright] = colour::to_wheel(settings::picked());
    STATE.set(Some(State { window, code, font: Default::default(), back: CreateSolidBrush(COLORREF(bgr(THEME.field))), scale, hue, strength, bright, drag: None, typing: false }));
    arrange();
    show_code();
    let _ = ShowWindow(window, SW_SHOW);
    let _ = SetForegroundWindow(window);
}

unsafe fn arrange() {
    let Some(s) = STATE.get() else { return };
    let mut font = LOGFONTW { lfHeight: -(14. * s.scale).round() as i32, lfWeight: 400, lfQuality: CLEARTYPE_QUALITY, ..Default::default() };
    for (to, c) in font.lfFaceName.iter_mut().zip("Segoe UI".encode_utf16()) { *to = c; }
    let font = CreateFontIndirectW(&font);
    if !s.font.is_invalid() { let _ = DeleteObject(s.font.into()); }
    change(|s| s.font = font);
    let line = 20.;
    let top = (FIELD[1] + FIELD[3] - line) / 2.;
    for (id, [l, t, r, b]) in [(APPLY, BUTTONS[0]), (CLOSE, BUTTONS[1]), (CODE, [FIELD[0] + 10., top, FIELD[2] - 10., top + line])] {
        let Ok(child) = GetDlgItem(Some(s.window), id as i32) else { continue };
        let _ = MoveWindow(child, (l * s.scale) as i32, (t * s.scale) as i32, ((r - l) * s.scale) as i32, ((b - t) * s.scale) as i32, true);
        SendMessageW(child, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
    }
}

unsafe fn show_code() {
    let Some(s) = change(|s| s.typing = true) else { return };
    let _ = SetWindowTextW(s.code, &HSTRING::from(format!("#{:06X}", colour::pack(s.colour()))));
    change(|s| s.typing = false);
}

unsafe fn typed() {
    let Some(s) = STATE.get().filter(|s| !s.typing) else { return };
    let mut text = [0u16; 16];
    let length = GetWindowTextW(s.code, &mut text) as usize;
    let Some(c) = colour::parse(String::from_utf16_lossy(&text[..length]).trim()) else { return };
    let [hue, strength, bright] = colour::to_wheel(c);
    change(|s| (s.hue, s.strength, s.bright) = (if strength > 0. { hue } else { s.hue }, strength, bright));
    try_out();
    let _ = InvalidateRect(Some(s.window), None, false);
}

unsafe fn drag(l: LPARAM, start: bool) {
    let Some(s) = STATE.get() else { return };
    let (x, y) = ((l.0 & 0xffff) as i16 as f64 / s.scale, (l.0 >> 16 & 0xffff) as i16 as f64 / s.scale);
    let (dx, dy) = (x - WHEEL[0], WHEEL[1] - y);
    let part = if !start { s.drag }
        else if dx.hypot(dy) <= WHEEL[2] + 6. { Some(Part::Wheel) }
        else if x > BAR[0] - 10. && x < BAR[2] + 10. && y > BAR[1] - 8. && y < BAR[3] + 8. { Some(Part::Bar) }
        else { None };
    if start {
        change(|s| s.drag = part);
        if part.is_some() { SetCapture(s.window); let _ = SetFocus(Some(s.window)); }
    }
    match part {
        Some(Part::Wheel) => {
            change(|s| {
                s.strength = (dx.hypot(dy) / WHEEL[2]).min(1.);
                if dx.hypot(dy) > 0.5 { s.hue = (dy.atan2(dx) / TAU * 6.).rem_euclid(6.); }
                if start && s.bright < 0.05 { s.bright = 1.; }
            });
        }
        Some(Part::Bar) => { change(|s| s.bright = ((x - BAR[0]) / (BAR[2] - BAR[0])).clamp(0., 1.)); }
        None => return,
    }
    try_out();
    show_code();
    let _ = InvalidateRect(Some(s.window), None, false);
}

fn try_out() { settings::try_out(STATE.get().map(|s| s.colour())) }

fn bgr(c: Rgb) -> u32 { let p = colour::pack(c); (p & 0xff) << 16 | p & 0xff00 | p >> 16 }

struct Picture { width: usize, scale: f64, from: [f64; 2], pixels: Vec<Rgb> }

impl Picture {
    fn new(area: RECT, scale: f64, back: Rgb) -> Self {
        let (width, height) = ((area.right - area.left).max(1) as usize, (area.bottom - area.top).max(1) as usize);
        Picture { width, scale, from: [area.left as f64, area.top as f64], pixels: vec![back; width * height] }
    }

    fn fill(&mut self, edge: impl Fn(f64, f64) -> f64, paint: impl Fn(f64, f64) -> Rgb) {
        for (i, pixel) in self.pixels.iter_mut().enumerate() {
            let (x, y) = (((i % self.width) as f64 + 0.5 + self.from[0]) / self.scale, ((i / self.width) as f64 + 0.5 + self.from[1]) / self.scale);
            let cover = (0.5 - edge(x, y) * self.scale).clamp(0., 1.);
            if cover > 0. { let c = paint(x, y); for k in 0..3 { pixel[k] += (c[k] - pixel[k]) * cover; } }
        }
    }

    unsafe fn show(&self, to: HDC, x: i32, y: i32) {
        let bits: Vec<u32> = self.pixels.iter().map(|&c| colour::pack(c)).collect();
        let height = bits.len() / self.width;
        let about = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: self.width as i32, biHeight: -(height as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        SetDIBitsToDevice(to, x, y, self.width as u32, height as u32, 0, 0, 0, height as u32, bits.as_ptr() as *const _, &about, DIB_RGB_COLORS);
    }
}

fn rounded([l, t, r, b]: [f64; 4], corner: f64) -> impl Fn(f64, f64) -> f64 {
    move |x, y| {
        let (dx, dy) = ((x - (l + r) / 2.).abs() - (r - l) / 2. + corner, (y - (t + b) / 2.).abs() - (b - t) / 2. + corner);
        dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - corner
    }
}

unsafe fn paint(s: &State) {
    let mut about = PAINTSTRUCT::default();
    let to = BeginPaint(s.window, &mut about);
    let mut area = RECT::default();
    let _ = GetClientRect(s.window, &mut area);
    let mut p = Picture::new(area, s.scale, THEME.back);
    let ring = |x0: f64, y0: f64, r: f64| move |x: f64, y: f64| (x - x0).hypot(y - y0) - r;

    p.fill(ring(WHEEL[0], WHEEL[1], WHEEL[2]), |x, y| {
        let (dx, dy) = (x - WHEEL[0], WHEEL[1] - y);
        colour::from_wheel((dy.atan2(dx) / TAU * 6.).rem_euclid(6.), (dx.hypot(dy) / WHEEL[2]).min(1.), 0.12 + 0.88 * s.bright)
    });
    p.fill(rounded(BAR, 7.), |x, _| colour::from_wheel(s.hue, s.strength, ((x - BAR[0]) / (BAR[2] - BAR[0])).clamp(0., 1.)));
    p.fill(rounded(SWATCH, 8.), |_, _| THEME.line);
    p.fill(rounded(SWATCH.map(|v| v), 8.), |x, y| if rounded([SWATCH[0] + 1., SWATCH[1] + 1., SWATCH[2] - 1., SWATCH[3] - 1.], 7.)(x, y) < 0. { s.colour() } else { THEME.line });
    p.fill(rounded(FIELD, 8.), |_, _| THEME.field);

    let angle = s.hue / 6. * TAU;
    let far = s.strength * WHEEL[2];
    let bar = BAR[0] + s.bright * (BAR[2] - BAR[0]);
    for (x, y, inside) in [
        (WHEEL[0] + angle.cos() * far, WHEEL[1] - angle.sin() * far, s.colour()),
        (bar, (BAR[1] + BAR[3]) / 2., s.colour()),
    ] {
        p.fill(ring(x, y, 10.5), |_, _| [0.05; 3]);
        p.fill(ring(x, y, 9.5), |_, _| [1.; 3]);
        p.fill(ring(x, y, 7.), |_, _| inside);
    }
    p.show(to, 0, 0);
    let _ = EndPaint(s.window, &about);
}

unsafe fn paint_button(s: &State, item: &DRAWITEMSTRUCT) {
    let apply = item.CtlID as usize == APPLY;
    let pressed = item.itemState.0 & ODS_SELECTED.0 != 0;
    let mut p = Picture::new(item.rcItem, s.scale, THEME.back);
    let area = [0., 0., (item.rcItem.right as f64) / s.scale, (item.rcItem.bottom as f64) / s.scale];
    let mut fill = if apply { THEME.text } else { THEME.field };
    if pressed { fill = fill.map(|v| v * 0.8); }
    if item.itemState.0 & ODS_FOCUS.0 != 0 && item.itemState.0 & ODS_NOFOCUSRECT.0 == 0 {
        p.fill(rounded(area, 8.), |_, _| [1., 0.6, 0.3]);
        p.fill(rounded([2., 2., area[2] - 2., area[3] - 2.], 6.), |_, _| THEME.back);
        p.fill(rounded([3., 3., area[2] - 3., area[3] - 3.], 5.), |_, _| fill);
    } else {
        p.fill(rounded(area, 8.), |_, _| fill);
    }
    p.show(item.hDC, 0, 0);
    let mut text = [0u16; 16];
    let length = GetWindowTextW(item.hwndItem, &mut text) as usize;
    SetBkMode(item.hDC, TRANSPARENT);
    SetTextColor(item.hDC, COLORREF(bgr(if apply { THEME.back } else { THEME.text })));
    let old = SelectObject(item.hDC, s.font.into());
    let mut area = item.rcItem;
    DrawTextW(item.hDC, &mut text[..length], &mut area, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    SelectObject(item.hDC, old);
}

unsafe extern "system" fn proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(s) = STATE.get().filter(|s| s.window == window) else { return DefWindowProcW(window, message, w, l) };
    match message {
        WM_PAINT => paint(&s),
        WM_ERASEBKGND => return LRESULT(1),
        WM_DRAWITEM => paint_button(&s, &*(l.0 as *const DRAWITEMSTRUCT)),
        WM_CTLCOLOREDIT => {
            let to = HDC(w.0 as *mut _);
            SetTextColor(to, COLORREF(bgr(THEME.text)));
            SetBkColor(to, COLORREF(bgr(THEME.field)));
            return LRESULT(s.back.0 as isize);
        }
        WM_LBUTTONDOWN => drag(l, true),
        WM_MOUSEMOVE => if s.drag.is_some() { drag(l, false) },
        WM_LBUTTONUP => { let _ = ReleaseCapture(); }
        WM_CAPTURECHANGED => { change(|s| s.drag = None); }
        WM_COMMAND => match (w.0 & 0xffff, (w.0 >> 16) as u32) {
            (APPLY, BN_CLICKED) => settings::use_single(s.colour(), true),
            (CLOSE, BN_CLICKED) => { let _ = DestroyWindow(window); }
            (CODE, EN_CHANGE) => typed(),
            _ => {}
        },
        WM_DPICHANGED => {
            change(|s| s.scale = (w.0 & 0xffff) as f64 / 96.);
            let to = &*(l.0 as *const RECT);
            let _ = SetWindowPos(window, None, to.left, to.top, to.right - to.left, to.bottom - to.top, SWP_NOZORDER | SWP_NOACTIVATE);
            arrange();
            let _ = InvalidateRect(Some(window), None, false);
        }
        WM_DESTROY => {
            STATE.set(None);
            settings::try_out(None);
            let _ = DeleteObject(s.font.into());
            let _ = DeleteObject(s.back.into());
        }
        _ => return DefWindowProcW(window, message, w, l),
    }
    LRESULT(0)
}
