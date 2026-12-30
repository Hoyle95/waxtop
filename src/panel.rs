use crate::colour::{self, Rgb};
use std::mem::size_of;
use windows::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    UI::{Controls::*, HiDpi::*, WindowsAndMessaging::*},
};
use windows::core::BOOL;

pub const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_CLIPCHILDREN.0);

pub struct Theme { pub back: Rgb, pub field: Rgb, pub line: Rgb, pub text: Rgb }
pub const THEME: Theme = Theme { back: [0.11, 0.10, 0.13], field: [0.18, 0.165, 0.205], line: [0.34, 0.32, 0.38], text: [0.95, 0.94, 0.96] };

pub unsafe fn place(size: [f64; 2]) -> (RECT, f64) {
    let mut at = POINT::default();
    let _ = GetCursorPos(&mut at);
    let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
    let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(monitor, &mut about);
    let (mut dpi, mut same) = (96, 96);
    let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
    let scale = dpi as f64 / 96.;
    let mut area = RECT { left: 0, top: 0, right: (size[0] * scale) as i32, bottom: (size[1] * scale) as i32 };
    let _ = AdjustWindowRectExForDpi(&mut area, STYLE, false, Default::default(), dpi);
    let (width, height, gap) = (area.right - area.left, area.bottom - area.top, (12. * scale) as i32);
    let (left, top) = (about.rcWork.right - width - gap, about.rcWork.bottom - height - gap);
    (RECT { left, top, right: left + width, bottom: top + height }, scale)
}

pub unsafe fn darken(window: HWND) {
    let dark = BOOL::from(true);
    for dark_title in [DWMWINDOWATTRIBUTE(19), DWMWA_USE_IMMERSIVE_DARK_MODE] { let _ = DwmSetWindowAttribute(window, dark_title, &dark as *const _ as *const _, 4); }
    let caption = COLORREF(bgr(THEME.back));
    let _ = DwmSetWindowAttribute(window, DWMWA_CAPTION_COLOR, &caption as *const _ as *const _, 4);
}

pub unsafe fn font(height: f64, weight: i32) -> HFONT {
    let mut font = LOGFONTW { lfHeight: -height.round() as i32, lfWeight: weight, lfQuality: CLEARTYPE_QUALITY, ..Default::default() };
    for (to, c) in font.lfFaceName.iter_mut().zip("Segoe UI".encode_utf16()) { *to = c; }
    CreateFontIndirectW(&font)
}

pub fn bgr(c: Rgb) -> u32 { let p = colour::pack(c); (p & 0xff) << 16 | p & 0xff00 | p >> 16 }

pub struct Picture { width: usize, scale: f64, from: [f64; 2], pixels: Vec<Rgb> }

impl Picture {
    pub fn new(area: RECT, scale: f64, back: Rgb) -> Self {
        let (width, height) = ((area.right - area.left).max(1) as usize, (area.bottom - area.top).max(1) as usize);
        Picture { width, scale, from: [area.left as f64, area.top as f64], pixels: vec![back; width * height] }
    }

    pub fn fill(&mut self, edge: impl Fn(f64, f64) -> f64, paint: impl Fn(f64, f64) -> Rgb) {
        for (i, pixel) in self.pixels.iter_mut().enumerate() {
            let (x, y) = (((i % self.width) as f64 + 0.5 + self.from[0]) / self.scale, ((i / self.width) as f64 + 0.5 + self.from[1]) / self.scale);
            let cover = (0.5 - edge(x, y) * self.scale).clamp(0., 1.);
            if cover > 0. { let c = paint(x, y); for k in 0..3 { pixel[k] += (c[k] - pixel[k]) * cover; } }
        }
    }

    pub unsafe fn show(&self, to: HDC, x: i32, y: i32) {
        let bits: Vec<u32> = self.pixels.iter().map(|&c| colour::pack(c)).collect();
        let height = bits.len() / self.width;
        let about = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: self.width as i32, biHeight: -(height as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        SetDIBitsToDevice(to, x, y, self.width as u32, height as u32, 0, 0, 0, height as u32, bits.as_ptr() as *const _, &about, DIB_RGB_COLORS);
    }
}

pub fn rounded([l, t, r, b]: [f64; 4], corner: f64) -> impl Fn(f64, f64) -> f64 {
    move |x, y| {
        let (dx, dy) = ((x - (l + r) / 2.).abs() - (r - l) / 2. + corner, (y - (t + b) / 2.).abs() - (b - t) / 2. + corner);
        dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - corner
    }
}

pub unsafe fn paint_button(item: &DRAWITEMSTRUCT, scale: f64, font: HFONT, main: bool) {
    let pressed = item.itemState.0 & ODS_SELECTED.0 != 0;
    let mut p = Picture::new(item.rcItem, scale, THEME.back);
    let area = [0., 0., (item.rcItem.right as f64) / scale, (item.rcItem.bottom as f64) / scale];
    let mut fill = if main { THEME.text } else { THEME.field };
    if pressed { fill = fill.map(|v| v * 0.8); }
    if item.itemState.0 & ODS_FOCUS.0 != 0 && item.itemState.0 & ODS_NOFOCUSRECT.0 == 0 {
        p.fill(rounded(area, 8.), |_, _| [1., 0.6, 0.3]);
        p.fill(rounded([2., 2., area[2] - 2., area[3] - 2.], 6.), |_, _| THEME.back);
        p.fill(rounded([3., 3., area[2] - 3., area[3] - 3.], 5.), |_, _| fill);
    } else {
        p.fill(rounded(area, 8.), |_, _| fill);
    }
    p.show(item.hDC, 0, 0);
    let mut text = [0u16; 64];
    let length = GetWindowTextW(item.hwndItem, &mut text) as usize;
    SetBkMode(item.hDC, TRANSPARENT);
    SetTextColor(item.hDC, COLORREF(bgr(if main { THEME.back } else { THEME.text })));
    let old = SelectObject(item.hDC, font.into());
    let mut area = item.rcItem;
    DrawTextW(item.hDC, &mut text[..length], &mut area, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    SelectObject(item.hDC, old);
}
