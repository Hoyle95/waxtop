use crate::{colour::{self, Rgb}, panel::*, settings, tray};
use std::{cell::Cell, f64::consts::TAU};
use windows::{core::*, Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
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

    let (place, scale) = place(SIZE);
    let Ok(window) = CreateWindowExW(Default::default(), class, w!("Waxtop colour"), STYLE, place.left, place.top, place.right - place.left, place.bottom - place.top, None, None, Some(instance), None) else { return };
    darken(window);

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
    let font = font(14. * s.scale, 400);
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

unsafe extern "system" fn proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(s) = STATE.get().filter(|s| s.window == window) else { return DefWindowProcW(window, message, w, l) };
    match message {
        WM_PAINT => paint(&s),
        WM_ERASEBKGND => return LRESULT(1),
        WM_DRAWITEM => {
            let item = &*(l.0 as *const DRAWITEMSTRUCT);
            paint_button(item, s.scale, s.font, item.CtlID as usize == APPLY);
        }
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
