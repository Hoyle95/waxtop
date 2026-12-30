#![windows_subsystem = "windows"]

mod about;
mod colour;
mod panel;
mod physics;
mod picker;
mod pool;
mod quality;
mod settings;
mod tray;

use colour::Rgb;
use physics::{Hand, Wax, STEP};
use quality::{Quality, LEVELS};
use std::{ffi::c_void, mem::size_of, sync::atomic::{AtomicBool, Ordering::Relaxed}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Direct3D::*, Direct3D11::*, Dwm::*, Dxgi::Common::*, Dxgi::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, Registry::*, StationsAndDesktops::*, Threading::*},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const MOST_BLOBS: usize = 160;
const MOST_TILES: usize = 576;
const MOST_LISTED: usize = 8192;
const CLASS: PCWSTR = w!("WaxtopScreen");
const STILL: PCWSTR = w!("WaxtopStill");
static SPOILT: AtomicBool = AtomicBool::new(false);
static OLD: AtomicBool = AtomicBool::new(false);
const HELP: &str = "waxtop [--colour #ff4d2e] [--lap MINUTES] [--blobs COUNT] [--mode dark|light] [--classic] [--each] [--no-mouse] [--fps COUNT] [--quality PERCENT] [--card NUMBER] | --stop | --startup on|off\n\n\
    --colour  one colour, for this run\n--lap     minutes to go through every colour (default 6, 0 keeps one colour)\n--blobs   how much wax on a widescreen monitor, 1 to 40 (default 16)\n--mode    dark or light (default: what the menu says)\n--classic a simpler, flat look\n--each    a separate lamp on each monitor, even when they line up\n--no-mouse  ignore the mouse\n--fps     pictures a second, 10 to 240 (default 30; at least 60 while you play with it)\n--quality percent of full sharpness, 10 to 100 (default: automatic)\n--card    which graphics card draws, counting from 0\n--preview FILE.bmp  save one picture instead (--at SECONDS picks the moment)\n--stop    close the running copy\n--startup start with Windows, or not";

struct Options { lap: f64, blobs: usize, classic: bool, each: bool, mouse: bool, fps: f64, light: Option<bool>, at: Option<f64>, quality: Option<f64>, card: Option<u32> }

#[repr(C)]
#[derive(Clone, Copy)]
struct Constants { blobs: [[f32; 4]; MOST_BLOBS], back: [f32; 4], low: [f32; 4], high: [f32; 4], size: [f32; 2], light: f32, count: f32, time: f32, far: f32, origin: [f32; 2], shape: [[f32; 4]; MOST_BLOBS], grid: [f32; 4], tiles: [[u32; 4]; MOST_TILES], lists: [u32; MOST_LISTED], columns: [f32; 4], pools: [[f32; 2]; pool::MOST] }

#[derive(Clone, Copy)]
struct Canvas { area: RECT }

impl Canvas {
    fn blobs(&self, each: usize) -> usize { ((each as f64 * self.wide() * 9. / 16.).round() as usize).max(each.min(10)) }
    fn height(&self) -> f64 { (self.area.bottom - self.area.top).max(1) as f64 }
    fn wide(&self) -> f64 { (self.area.right - self.area.left).max(1) as f64 / self.height() }
}

impl Default for Constants {
    fn default() -> Self { unsafe { std::mem::zeroed() } }
}

struct Gpu { device: ID3D11Device, context: ID3D11DeviceContext, factory: IDXGIFactory2, constants: ID3D11Buffer, software: bool }

struct Stopwatch { whole: ID3D11Query, start: ID3D11Query, end: ID3D11Query, waiting: bool, total: f64, count: u32 }

impl Stopwatch {
    unsafe fn new(gpu: &Gpu) -> Result<Self> {
        let make = |kind| { let mut query = None; gpu.device.CreateQuery(&D3D11_QUERY_DESC { Query: kind, MiscFlags: 0 }, Some(&mut query)).map(|_| query.unwrap()) };
        Ok(Stopwatch { whole: make(D3D11_QUERY_TIMESTAMP_DISJOINT)?, start: make(D3D11_QUERY_TIMESTAMP)?, end: make(D3D11_QUERY_TIMESTAMP)?, waiting: false, total: 0., count: 0 })
    }

    unsafe fn begin(&mut self, gpu: &Gpu) -> bool {
        if self.waiting {
            let (mut about, mut start, mut end) = (D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default(), 0u64, 0u64);
            let later = D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32;
            let _ = gpu.context.GetData(&self.whole, Some(&mut about as *mut _ as *mut c_void), size_of::<D3D11_QUERY_DATA_TIMESTAMP_DISJOINT>() as u32, later);
            let _ = gpu.context.GetData(&self.start, Some(&mut start as *mut _ as *mut c_void), 8, later);
            let _ = gpu.context.GetData(&self.end, Some(&mut end as *mut _ as *mut c_void), 8, later);
            if about.Frequency == 0 || end == 0 { return false; }
            self.waiting = false;
            if !about.Disjoint.as_bool() && end > start {
                self.total += (end - start) as f64 / about.Frequency as f64 * 1000.;
                self.count += 1;
            }
        }
        gpu.context.Begin(&self.whole);
        gpu.context.End(&self.start);
        true
    }

    unsafe fn finish(&mut self, gpu: &Gpu) {
        gpu.context.End(&self.end);
        gpu.context.End(&self.whole);
        self.waiting = true;
    }

    fn average(&mut self) -> Option<f64> {
        if self.count < 20 { return None; }
        let average = self.total / self.count as f64;
        (self.total, self.count) = (0., 0);
        Some(average)
    }
}

#[derive(Clone, Copy)]
struct Home { parent: HWND, host: HWND, icons: Option<HWND> }

unsafe fn find_home() -> Result<Home> {
    let desktop = FindWindowW(w!("Progman"), None)?;
    let raised = WINDOW_EX_STYLE(GetWindowLongW(desktop, GWL_EXSTYLE) as u32).contains(WS_EX_NOREDIRECTIONBITMAP);
    OLD.store(!raised, Relaxed);
    if raised { return Ok(Home { parent: desktop, host: desktop, icons: Some(FindWindowExW(Some(desktop), None, w!("SHELLDLL_DefView"), None)?) }); }
    find_old_home(desktop)
}

unsafe fn find_old_home(desktop: HWND) -> Result<Home> {
    let holds_icons = |window: HWND| FindWindowExW(Some(window), None, w!("SHELLDLL_DefView"), None).is_ok();
    let mut host = desktop;
    let mut last = None;
    while !holds_icons(host) {
        host = FindWindowExW(None, last, w!("WorkerW"), None)?;
        last = Some(host);
    }
    let parent = FindWindowExW(None, Some(host), w!("WorkerW"), None)?;
    if !IsWindowVisible(parent).as_bool() { let _ = ShowWindow(parent, SW_SHOWNA); }
    Ok(Home { parent, host, icons: None })
}

struct Screen { window: HWND, area: RECT, work: RECT, canvas: Canvas, lamp: usize, swap: IDXGISwapChain1, view: Option<ID3D11RenderTargetView>, scale: f64, start: f64, covered: bool, hidden: bool, drawn: Instant }

impl Drop for Screen {
    fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.window); } }
}

fn main() {
    let mut options = Options { lap: 6., blobs: 16, classic: false, each: false, mouse: true, fps: 30., light: None, at: None, quality: None, card: None };
    let mut stop = false;
    let mut picture = None;
    let mut given = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let good = match arg.as_str() {
            "--classic" => { options.classic = true; true }
            "--each" => { options.each = true; true }
            "--fps" => args.next().and_then(|v| v.parse().ok()).filter(|v| (10. ..=240.).contains(v)).map(|v| options.fps = v).is_some(),
            "--quality" => args.next().and_then(|v| v.parse::<f64>().ok()).filter(|v| (10. ..=100.).contains(v)).map(|v| options.quality = Some(v / 100.)).is_some(),
            "--card" => args.next().and_then(|v| v.parse().ok()).map(|v| options.card = Some(v)).is_some(),
            "--no-mouse" => { options.mouse = false; true }
            "--mode" => match args.next().as_deref() { Some("light") => { options.light = Some(true); true } Some("dark") => { options.light = Some(false); true } _ => false },
            "--preview" => { picture = args.next(); picture.is_some() }
            "--at" => { options.at = args.next().and_then(|v| v.parse().ok()).filter(|v: &f64| v.is_finite() && *v >= 0.); options.at.is_some() }
            "--startup" => match args.next().as_deref() {
                Some(v @ ("on" | "off")) => { if let Err(e) = settings::start_with_windows(v == "on") { say(&format!("Starting with Windows could not be changed.\n\n{e}")); } return }
                _ => false,
            },
            "--stop" => { stop = true; true }
            "--colour" | "--color" => args.next().and_then(|v| colour::parse(&v)).map(|c| given = Some(c)).is_some(),
            "--lap" => args.next().and_then(|v| v.parse().ok()).filter(|v: &f64| v.is_finite() && *v >= 0.).map(|v| options.lap = v).is_some(),
            "--blobs" => args.next().and_then(|v| v.parse().ok()).filter(|v| (1..=40).contains(v)).map(|v| options.blobs = v).is_some(),
            _ => false,
        };
        if !good { return say(HELP); }
    }
    if picture.is_none() { settings::load(); }
    if let Some(c) = given { settings::use_single(c, false); }
    if let Some(file) = picture {
        if let Err(e) = unsafe { preview(&options, &file) } { say(&format!("The preview failed.\n\n{e}")); }
        return;
    }
    options.at = None;
    unsafe {
        let running = || OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("Local\\WaxtopRunning")).map(|h| { let _ = CloseHandle(h); }).is_ok();
        let Ok(quit) = CreateEventW(None, true, false, w!("Local\\WaxtopQuit")) else { return };
        if stop {
            if !running() { return; }
            let _ = SetEvent(quit);
            for _ in 0..200 { if !running() { break; } std::thread::sleep(Duration::from_millis(50)); }
            return;
        }
        let Ok(_mutex) = CreateMutexW(None, false, w!("Local\\WaxtopRunning")) else { return };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(window) = FindWindowW(tray::CLASS, None) { let _ = PostMessageW(Some(window), tray::ALREADY, WPARAM(0), LPARAM(0)); }
            return;
        }
        let Ok(wake) = CreateEventW(None, false, false, None) else { return };
        settings::WAKE.store(wake.0 as usize, Relaxed);
        let handle = quit.0 as usize;
        let tray = std::thread::spawn(move || tray::run(HANDLE(handle as *mut _)));

        live(&options, quit, wake);
        if OLD.load(Relaxed) { let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, None, SPIF_UPDATEINIFILE); }

        if let Ok(window) = FindWindowW(tray::CLASS, None) { let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)); let _ = tray.join(); }
    }
}

unsafe fn register_classes() {
    let class = WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: GetModuleHandleW(None).unwrap_or_default().into(), lpszClassName: CLASS, ..Default::default() };
    RegisterClassW(&class);
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(still_proc), lpszClassName: STILL, ..class });
}

unsafe fn live(options: &Options, quit: HANDLE, wake: HANDLE) {
    register_classes();
    let mut world = World::new(options);
    let mut failures = 0;
    loop {
        if (settings::PAUSED.load(Relaxed) || world.software) && !world.stills.is_empty() && hold(options, quit, wake, &world) { return; }
        let began = Instant::now();
        match run(options, quit, &mut world) {
            Ok(End::Quit) => return,
            Ok(End::Paused) => continue,
            Ok(End::Changed) => failures = 0,
            Err(e) => {
                failures = if began.elapsed() > Duration::from_secs(30) { 1 } else { failures + 1 };
                if failures > 30 { return say(&format!("Waxtop could not draw on the desktop.\n\n{e}")); }
            }
        }
        if WaitForSingleObject(quit, 1000) == WAIT_OBJECT_0 { return; }
    }
}

struct World { lamps: Vec<Lamp>, seed: f64, time: f64, look: Look, chosen: Option<Rgb>, light: bool, stills: Vec<Still>, quality: Quality, software: bool }

impl World {
    fn new(options: &Options) -> Self {
        World { lamps: vec![], seed: clock() % 10_000., time: 0., look: Look::now(options), chosen: settings::single(), light: false, stills: vec![], quality: Quality::default(), software: false }
    }
}

enum End { Quit, Paused, Changed }

#[derive(Clone, Copy)]
struct Look { colour: Rgb, spread: f64 }

impl Look {
    fn now(options: &Options) -> Look {
        if let Some(colour) = settings::single() { return Look { colour, spread: 0.5 }; }
        let first = colour::unpack(0xff4d2e);
        let colour = if options.lap > 0. { colour::drift(first, options.at.unwrap_or_else(clock) / (options.lap * 60.) % 1.) } else { first };
        Look { colour, spread: 1. }
    }

    fn towards(self, to: Look, part: f64) -> Look {
        let mix = |a: f64, b: f64| a + (b - a) * part;
        Look { colour: std::array::from_fn(|k| mix(self.colour[k], to.colour[k])), spread: mix(self.spread, to.spread) }
    }

    fn near(self, to: Look) -> bool {
        self.colour.iter().zip(to.colour).all(|(a, b)| (a - b).abs() < 0.01) && (self.spread - to.spread).abs() < 0.01
    }
}

fn say(text: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Waxtop"), MB_OK | MB_ICONINFORMATION); }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => { let _ = ValidateRect(Some(window), None); LRESULT(0) }
        _ => DefWindowProcW(window, message, w, l),
    }
}

unsafe fn show_picture(to: HDC, picture: HBITMAP) {
    let mut about = BITMAP::default();
    GetObjectW(picture.into(), size_of::<BITMAP>() as i32, Some(&mut about as *mut _ as *mut c_void));
    let from = CreateCompatibleDC(Some(to));
    let old = SelectObject(from, picture.into());
    let _ = BitBlt(to, 0, 0, about.bmWidth, about.bmHeight, Some(from), 0, 0, SRCCOPY);
    SelectObject(from, old);
    let _ = DeleteDC(from);
}

unsafe extern "system" fn still_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let picture = HBITMAP(GetWindowLongPtrW(window, GWLP_USERDATA) as *mut c_void);
    match message {
        WM_PAINT if !picture.is_invalid() => {
            let mut about = PAINTSTRUCT::default();
            let to = BeginPaint(window, &mut about);
            show_picture(to, picture);
            let _ = EndPaint(window, &about);
            return LRESULT(0);
        }
        WM_PAINT => SPOILT.store(true, Relaxed),
        WM_NCDESTROY if !picture.is_invalid() => { SetWindowLongPtrW(window, GWLP_USERDATA, 0); let _ = DeleteObject(picture.into()); }
        _ => {}
    }
    window_proc(window, message, w, l)
}

unsafe fn run(options: &Options, quit: HANDLE, world: &mut World) -> Result<End> {
    let desktop = FindWindowW(w!("Progman"), None)?;
    SendMessageTimeoutW(desktop, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
    show_lamp(options, quit, world, find_home()?)
}

unsafe fn show_lamp(options: &Options, quit: HANDLE, world: &mut World, home: Home) -> Result<End> {
    let gpu = set_up_gpu(options)?;
    let areas = monitors();
    let World { lamps, seed, time, look, chosen, light: last_light, stills, quality, software } = world;
    *software = gpu.software;
    if stills.iter().any(|s| !IsWindow(Some(s.window)).as_bool()) { stills.clear(); }
    let seed = *seed;
    if areas.is_empty() { return Ok(End::Changed); }
    let (canvases, places) = share_out(&areas, options.each);
    if !lamps.iter().map(|l| l.canvas.area).eq(canvases.iter().map(|c| c.area)) {
        *lamps = canvases.iter().enumerate().map(|(i, &canvas)| {
            let mut lamp = Lamp::new(canvas, options.blobs, (seed + i as f64 * 3777.).to_bits());
            lamp.run(45., None);
            lamp
        }).collect();
    }
    let mut screens: Vec<Screen> = Vec::new();
    for (area, &place) in areas.iter().zip(&places) {
        let mut screen = add_screen(&gpu, home, stills.first().map(|s| s.window), options.quality.unwrap_or(LEVELS[quality.level]), *area, canvases[place], seed + place as f64 * 3777.)?;
        screen.lamp = place;
        screens.push(screen);
    }

    let timer = Owned::new(CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).or_else(|_| CreateWaitableTimerExW(None, None, 0, TIMER_ALL_ACCESS.0))?);
    let mut stopwatch = Stopwatch::new(&gpu)?;
    let (mut judged, mut settled) = (Instant::now(), Instant::now());
    let mut bright = light(options);
    let mut checked = Instant::now();
    let mut first = true;
    let mut before = Instant::now();
    let mut frames = 0;
    let mut mouse = Mouse::default();
    loop {
        let fps = if mouse.playing() { options.fps.max(60.) } else { options.fps };
        SetWaitableTimer(*timer, &-((1e7 / fps) as i64),
            0, None, None, false)?;
        loop {
            let woke = MsgWaitForMultipleObjects(Some(&[quit, *timer]), false, INFINITE, QS_ALLINPUT);
            if woke == WAIT_OBJECT_0 { return Ok(End::Quit); }
            if woke == WAIT_FAILED { return Err(Error::from_thread()); }
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&message); }
            if woke.0 == WAIT_OBJECT_0.0 + 1 { break; }
        }

        let paused = settings::PAUSED.load(Relaxed) || gpu.software;

        if first || checked.elapsed() > Duration::from_millis(if screens.iter().any(|s| s.hidden || s.covered) { 100 } else { 300 }) {
            checked = Instant::now();
            if screens.iter().any(|s| !IsWindow(Some(s.window)).as_bool()) || monitors() != areas { return Ok(End::Changed); }
            bright = light(options);
            if stills.is_empty() { keep_above_wallpaper(home, &screens.iter().map(|s| s.window).collect::<Vec<_>>()); }
            let (locked, windows) = (locked(), windows());
            for s in &mut screens {
                s.covered = locked || windows.iter().any(|w| contains(&w.area, &s.area));
                s.hidden = s.covered || hidden(s.work, &windows);
            }
        }

        let passed = before.elapsed().as_secs_f64().min(0.1);
        before = Instant::now();
        let now_chosen = settings::single();
        let goal = if paused && now_chosen.is_none() && chosen.is_none() { *look } else { Look::now(options) };
        *look = look.towards(goal, 1. - (if settings::trying() { -14. } else { -3. } * passed).exp());
        if paused {
            mouse.let_go(lamps);
            if look.near(goal) && !settings::trying() {
                (*chosen, *last_light) = (now_chosen, bright);
                let mut made = Vec::new();
                for s in &screens {
                    made.push(capture(&gpu, &lamps[s.lamp], s.area, s.canvas, *time + s.start, options, *look, bright, |pixels, row| add_still(home, s.area, pixels, row))?);
                }
                let _ = DwmFlush();
                *stills = made;
                SPOILT.store(false, Relaxed);
                return Ok(End::Paused);
            }
        } else {
            *chosen = now_chosen;
            *time += passed;
        }
        if !paused && !options.classic {
            let hand = if options.mouse && passed > 0. { mouse.look(home.host, lamps, passed) } else { None };
            for (i, lamp) in lamps.iter_mut().enumerate() {
                if screens.iter().any(|s| s.lamp == i && !s.covered) { lamp.run(passed, hand.filter(|h| h.0 == i).map(|h| h.1)); }
            }
        }
        let due = |s: &Screen| first || !s.covered && !(s.hidden && s.drawn.elapsed() < Duration::from_millis(500));
        let timed = screens.iter().any(due) && stopwatch.begin(&gpu);
        let mut painted: Vec<&mut Screen> = screens.iter_mut().filter(|s| due(s)).collect();
        for s in &painted {
            if let Some(view) = &s.view { paint(&gpu, view, s.scale, &lamps[s.lamp], s.area, s.canvas, *time + s.start, options, *look, bright); }
        }
        if timed { stopwatch.finish(&gpu); }
        for s in &mut painted {
            s.drawn = Instant::now();
            let shown = s.swap.Present(0, DXGI_PRESENT_DO_NOT_WAIT);
            if shown != DXGI_ERROR_WAS_STILL_DRAWING { shown.ok()?; }
        }
        if options.quality.is_none() && !paused && !mouse.playing() && judged.elapsed() > Duration::from_secs(2) {
            if let Some(milliseconds) = stopwatch.average() {
                judged = Instant::now();
                if quality.judge(milliseconds, settled.elapsed().as_secs_f64()) {
                    settled = Instant::now();
                    for s in &mut screens { s.resize(&gpu, LEVELS[quality.level])?; }
                }
            }
        }
        first = false;
        frames += 1;
        if frames == 3 { stills.clear(); }
    }
}

#[derive(Default)]
struct Mouse { at: POINT, down: bool, holding: Option<Hold>, played: Option<Instant> }

struct Hold { lamp: usize, empty: bool, since: Instant, from: POINT, dragged: bool }

impl Mouse {
    fn playing(&self) -> bool { self.holding.is_some() || self.played.is_some_and(|t| t.elapsed() < Duration::from_secs(4)) }

    unsafe fn look(&mut self, desktop: HWND, lamps: &mut [Lamp], passed: f64) -> Option<(usize, Hand)> {
        let mut at = POINT::default();
        if GetCursorPos(&mut at).is_err() { self.let_go(lamps); return None; }
        let moved = [(at.x - self.at.x) as f64, (at.y - self.at.y) as f64];
        self.at = at;
        let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        let down = GetAsyncKeyState(button.0 as i32) < 0;
        let pressed = down && !self.down;
        self.down = down;
        if let Some(hold) = &mut self.holding {
            hold.dragged |= (at.x - hold.from.x).abs().max((at.y - hold.from.y).abs()) > 10 || hold.since.elapsed() > Duration::from_millis(300);
            if !down && !hold.dragged {
                let lamp = &mut lamps[hold.lamp];
                let (area, height) = (lamp.canvas.area, lamp.canvas.height());
                let (x, y) = ((at.x - area.left) as f64 / height, 1. - (at.y - area.top) as f64 / height);
                lamp.near.cut_at(x, y);
                lamp.far.cut_at(x, y);
            }
        }
        if !down { self.let_go(lamps); }

        let lamp = match &self.holding {
            Some(hold) => hold.lamp,
            None => {
                if !pressed { return None; }
                if GetAncestor(WindowFromPoint(at), GA_ROOT) != desktop { return None; }
                lamps.iter().position(|l| contains(&l.canvas.area, &RECT { left: at.x, top: at.y, right: at.x + 1, bottom: at.y + 1 }))?
            }
        };
        let (area, height) = (lamps[lamp].canvas.area, lamps[lamp].canvas.height());
        let mut hand = Hand { x: (at.x - area.left) as f64 / height, y: 1. - (at.y - area.top) as f64 / height, vx: moved[0] / height / passed, vy: -moved[1] / height / passed, empty: false };
        if pressed {
            (hand.vx, hand.vy) = (0., 0.);
            let Lamp { near, far, .. } = &mut lamps[lamp];
            let empty = !(near.grab_pool(hand, -0.005) || near.grab(hand) || near.grab_pool(hand, 0.02) || far.grab(hand));
            self.holding = Some(Hold { lamp, empty, since: Instant::now(), from: at, dragged: false });
        }
        hand.empty = self.holding.as_ref().is_some_and(|h| h.empty);
        Some((lamp, hand))
    }

    fn let_go(&mut self, lamps: &mut [Lamp]) {
        if let Some(hold) = self.holding.take() { self.played = Some(Instant::now()); lamps[hold.lamp].near.release(); lamps[hold.lamp].far.release(); }
    }
}

fn clock() -> f64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64() }

unsafe fn set_up_gpu(options: &Options) -> Result<Gpu> {
    let card: Option<IDXGIAdapter> = match options.card { Some(n) => Some(CreateDXGIFactory1::<IDXGIFactory1>()?.EnumAdapters1(n)?.cast()?), None => None };
    let make = |kind| {
        let (mut device, mut context) = (None, None);
        D3D11CreateDevice(card.as_ref().filter(|_| kind == D3D_DRIVER_TYPE_UNKNOWN), kind, HMODULE::default(), D3D11_CREATE_DEVICE_SINGLETHREADED, Some(&[D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context)).map(|_| (device.unwrap(), context.unwrap()))
    };
    let (device, context) = make(if card.is_some() { D3D_DRIVER_TYPE_UNKNOWN } else { D3D_DRIVER_TYPE_HARDWARE }).or_else(|_| make(D3D_DRIVER_TYPE_WARP))?;
    let adapter = device.cast::<IDXGIDevice>()?.GetAdapter()?;
    let software = adapter.cast::<IDXGIAdapter1>()?.GetDesc1()?.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0;
    let factory: IDXGIFactory2 = adapter.GetParent()?;

    let (vs, ps): (&[u8], &[u8]) = if options.classic {
        (include_bytes!(concat!(env!("OUT_DIR"), "/classic.vs")), include_bytes!(concat!(env!("OUT_DIR"), "/classic.ps")))
    } else {
        (include_bytes!(concat!(env!("OUT_DIR"), "/lamp.vs")), include_bytes!(concat!(env!("OUT_DIR"), "/lamp.ps")))
    };
    let (mut vertex, mut pixel, mut constants) = (None, None, None);
    device.CreateVertexShader(vs, None, Some(&mut vertex))?;
    device.CreatePixelShader(ps, None, Some(&mut pixel))?;
    let about = D3D11_BUFFER_DESC { ByteWidth: size_of::<Constants>() as u32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() };
    device.CreateBuffer(&about, None, Some(&mut constants))?;
    context.VSSetShader(&vertex.unwrap(), None);
    context.PSSetShader(&pixel.unwrap(), None);
    context.VSSetConstantBuffers(0, Some(&[constants.clone()]));
    context.PSSetConstantBuffers(0, Some(&[constants.clone()]));
    context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    Ok(Gpu { device, context, factory, constants: constants.unwrap(), software })
}

fn scaled(area: RECT, scale: f64) -> [u32; 2] { [area.right - area.left, area.bottom - area.top].map(|v| (v as f64 * scale).round().max(1.) as u32) }

impl Screen {
    unsafe fn resize(&mut self, gpu: &Gpu, scale: f64) -> Result<()> {
        gpu.context.OMSetRenderTargets(None, None);
        self.view = None;
        gpu.context.Flush();
        let [width, height] = scaled(self.area, scale);
        self.swap.ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, Default::default())?;
        gpu.device.CreateRenderTargetView(&self.swap.GetBuffer::<ID3D11Texture2D>(0)?, None, Some(&mut self.view))?;
        self.scale = scale;
        Ok(())
    }
}

unsafe fn add_window(home: Home, class: PCWSTR, area: RECT) -> Result<HWND> {
    let mut at = [POINT { x: area.left, y: area.top }];
    MapWindowPoints(None, Some(home.parent), &mut at);
    let style = if home.icons.is_some() { WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT } else { WS_EX_NOACTIVATE };
    CreateWindowExW(style, class, w!("Waxtop"), WS_CHILD, at[0].x, at[0].y, area.right - area.left, area.bottom - area.top, Some(home.parent), None, None, None)
}

unsafe fn add_screen(gpu: &Gpu, home: Home, still: Option<HWND>, scale: f64, area: RECT, canvas: Canvas, start: f64) -> Result<Screen> {
    let [width, height] = scaled(area, scale);
    let window = add_window(home, CLASS, area)?;
    let made = (|| {
        if home.icons.is_some() { SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)?; }
        let about = DXGI_SWAP_CHAIN_DESC1 {
            Width: width, Height: height, Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD, AlphaMode: DXGI_ALPHA_MODE_IGNORE, ..Default::default()
        };
        let swap = gpu.factory.CreateSwapChainForHwnd(&gpu.device, window, &about, None, None)?;
        let mut view = None;
        gpu.device.CreateRenderTargetView(&swap.GetBuffer::<ID3D11Texture2D>(0)?, None, Some(&mut view))?;
        SetWindowPos(window, Some(still.or(home.icons).unwrap_or(HWND_TOP)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
        Ok((swap, view))
    })();
    match made {
        Ok((swap, view)) => Ok(Screen { window, area, work: work_area(area), canvas, lamp: 0, swap, view, scale, start, covered: false, hidden: false, drawn: Instant::now() }),
        Err(e) => { let _ = DestroyWindow(window); Err(e) }
    }
}

fn classic(t: f64, wide: f64, high: Rgb, light: bool, count: usize) -> Constants {
    let blobs = std::array::from_fn(|n| {
        if n >= count { return [0.; 4]; }
        let turn = n as f64 * 2.399;
        let i = (n % 10) as f64;
        let up = (t / (9. + i * 1.7) + turn * 1.7).sin();
        let x = wide * ((n as f64 + 0.5) / count as f64 + 0.06 * (t / (13. + i) + turn).sin());
        let radius = (0.062 + 0.034 * ((n * 7) % 5) as f64 / 4.) * (1. + 0.1 * (t / 5. + turn).sin()) * (0.55 + wide * 0.3).min(1.);
        [x as f32, (0.5 + 0.56 * up) as f32, radius as f32, 0.]
    });
    let soft = |c: Rgb| if light { c.map(|v| v + (1. - v) * 0.38) } else { c };
    let back = high.map(|v| if light { v + (1. - v) * 0.84 } else { v * 0.09 + 0.012 });
    Constants { blobs, back: four(back), low: four(soft(colour::second(high))), high: four(soft(high)), count: count as f32, ..Default::default() }
}

struct Lamp { far: Wax, near: Wax, owed: f64, canvas: Canvas }

impl Lamp {
    fn new(canvas: Canvas, blobs: usize, seed: u64) -> Self {
        let count = canvas.blobs(blobs);
        let wide = canvas.wide();
        let small = (0.55 + wide * 0.3).min(1.);
        let far = Wax::new(wide, count / 3, [0.025 * small, 0.105 * small], seed);
        let near = Wax::new(wide, count - count / 3, [0.030 * small, 0.170 * small], seed ^ 0x5EED).with_pools();
        Lamp { far, near, owed: 0., canvas }
    }

    fn run(&mut self, seconds: f64, hand: Option<Hand>) {
        self.owed += seconds;
        while self.owed >= STEP { self.far.step(hand); self.near.step(hand); self.owed -= STEP; }
    }

    fn picture(&self, t: f64, Look { colour, spread }: Look, area: RECT, scale: f64) -> Constants {
        let height = self.canvas.height() * scale;
        let size = scaled(area, scale).map(|v| v as f64);
        let side = (size[0].max(size[1]) / 24.).ceil();
        let [across, down] = size.map(|v| (v / side).ceil() as usize);
        let (left, top) = ((area.left - self.canvas.area.left) as f64 * scale, (area.top - self.canvas.area.top) as f64 * scale);
        let mut lists = vec![(Vec::<u32>::new(), 0); across * down];

        let (mut blobs, mut shape, mut kept) = ([[0.; 4]; MOST_BLOBS], [[0.; 4]; MOST_BLOBS], 0);
        for (layer, wax) in [&self.far, &self.near].into_iter().enumerate() {
            for b in &wax.blobs {
                let reach = (b.longest() * 3. + 0.025) * height;
                let at = [b.x * height - left, (1. - b.y) * height - top];
                let first = at.map(|v| ((v - reach) / side).floor().max(0.) as usize);
                let last = at.map(|v| ((v + reach) / side).floor());
                if kept == MOST_BLOBS || last[0] < 0. || last[1] < 0. || first[0] >= across || first[1] >= down { continue; }
                for y in first[1]..=(last[1] as usize).min(down - 1) {
                    for x in first[0]..=(last[0] as usize).min(across - 1) {
                        let away = |v: f64, k: usize| (k as f64 * side - v).max(v - (k + 1) as f64 * side).max(0.);
                        if away(at[0], x).hypot(away(at[1], y)) < reach { lists[y * across + x].0.push(kept as u32); }
                    }
                }
                blobs[kept] = [b.x as f32, b.y as f32, b.drawn_radius() as f32, 0.];
                shape[kept] = b.shape().map(|v| v as f32);
                kept += 1;
            }
            if layer == 0 { for list in &mut lists { list.1 = list.0.len(); } }
        }
        let (mut tiles, mut listed, mut used) = ([[0; 4]; MOST_TILES], [0; MOST_LISTED], 0);
        for (tile, (list, far)) in tiles.iter_mut().zip(&lists) {
            let count = list.len().min(MOST_LISTED - used);
            listed[used..used + count].copy_from_slice(&list[..count]);
            *tile = [used as u32, (*far).min(count) as u32, count as u32, 0];
            used += count;
        }
        let mut pools = [[0.; 2]; pool::MOST];
        let [bottom, top] = &self.near.pools[..] else { unreachable!("the near layer has two pools") };
        for (out, (b, t)) in pools.iter_mut().zip(bottom.height.iter().zip(&top.height)) { *out = [*b as f32, *t as f32]; }
        Constants {
            pools, columns: [(1. / bottom.gap) as f32, (bottom.height.len() - 1) as f32, 0., 0.],
            blobs, shape, tiles, lists: listed, grid: [across as f32, side as f32, size[0] as f32, size[1] as f32], time: (t % 100_000.) as f32,
            back: four(colour::turned(colour, -0.75 * spread)), low: four(colour::turned(colour, 0.5 * spread)), high: four(colour::turned(colour, 0.)), ..Default::default()
        }
    }
}

fn four(c: Rgb) -> [f32; 4] { [c[0] as f32, c[1] as f32, c[2] as f32, 1.] }

unsafe fn paint(gpu: &Gpu, view: &ID3D11RenderTargetView, scale: f64, lamp: &Lamp, area: RECT, canvas: Canvas, t: f64, options: &Options, look: Look, light: bool) {
    let (wide, height) = (canvas.wide(), canvas.height() * scale);
    let origin = [area.left - canvas.area.left, area.top - canvas.area.top].map(|v| (v as f64 * scale) as f32);
    let [across, down] = scaled(area, scale).map(|v| v as f32);
    let made = if options.classic { classic(t, wide, look.colour, light, canvas.blobs(options.blobs).min(MOST_BLOBS)) } else { lamp.picture(t, look, area, scale) };
    let constants = Constants { size: [(wide * height) as f32, height as f32], light: light as u8 as f32, origin, ..made };
    gpu.context.UpdateSubresource(&gpu.constants, 0, None, &constants as *const _ as *const c_void, 0, 0);
    gpu.context.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: across, Height: down, MaxDepth: 1., ..Default::default() }]));
    gpu.context.OMSetRenderTargets(Some(&[Some(view.clone())]), None);
    if options.classic { gpu.context.Draw(3, 0); } else { gpu.context.DrawInstanced(6, (constants.grid[0] * (constants.grid[3] / constants.grid[1]).ceil()) as u32, 0, 0); }
}

unsafe fn capture<T>(gpu: &Gpu, lamp: &Lamp, area: RECT, canvas: Canvas, t: f64, options: &Options, look: Look, light: bool, take: impl FnOnce(&[u8], usize) -> Result<T>) -> Result<T> {
    let (width, height) = ((area.right - area.left).max(1) as u32, (area.bottom - area.top).max(1) as u32);
    let mut about = D3D11_TEXTURE2D_DESC {
        Width: width, Height: height, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32, ..Default::default()
    };
    let (mut target, mut copy, mut view) = (None, None, None);
    gpu.device.CreateTexture2D(&about, None, Some(&mut target))?;
    (about.Usage, about.BindFlags, about.CPUAccessFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32);
    gpu.device.CreateTexture2D(&about, None, Some(&mut copy))?;
    let (target, copy) = (target.unwrap(), copy.unwrap());
    gpu.device.CreateRenderTargetView(&target, None, Some(&mut view))?;
    paint(gpu, &view.unwrap(), 1., lamp, area, canvas, t, options, look, light);
    gpu.context.CopyResource(&copy, &target);
    let mut map = D3D11_MAPPED_SUBRESOURCE::default();
    gpu.context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
    let row = map.RowPitch as usize;
    let taken = take(std::slice::from_raw_parts(map.pData as *const u8, row * (height as usize - 1) + width as usize * 4), row);
    gpu.context.Unmap(&copy, 0);
    taken
}

struct Still { window: HWND, area: RECT }

impl Drop for Still {
    fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.window); } }
}

unsafe fn add_still(home: Home, area: RECT, pixels: &[u8], row: usize) -> Result<Still> {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let still = Still { window: add_window(home, STILL, area)?, area };
    let about = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: (row / 4) as i32, biHeight: -height, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    if home.icons.is_none() {
        let screen = GetDC(None);
        let picture = CreateCompatibleBitmap(screen, width, height);
        let lines = SetDIBits(Some(screen), picture, 0, height as u32, pixels.as_ptr() as *const c_void, &about, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        SetWindowLongPtrW(still.window, GWLP_USERDATA, picture.0 as _);
        if lines == 0 { return Err(Error::from(E_FAIL)); }
        SetWindowPos(still.window, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
        let _ = UpdateWindow(still.window);
        return Ok(still);
    }
    SetLayeredWindowAttributes(still.window, COLORREF(0), 0, LWA_ALPHA)?;
    SetWindowPos(still.window, home.icons, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
    let to = GetDC(Some(still.window));
    let lines = SetDIBitsToDevice(to, 0, 0, width as u32, height as u32, 0, 0, 0, height as u32, pixels.as_ptr() as *const c_void, &about, DIB_RGB_COLORS);
    let _ = GdiFlush();
    ReleaseDC(Some(still.window), to);
    if lines == 0 { return Err(Error::from(E_FAIL)); }
    let _ = ValidateRect(Some(still.window), None);
    SetLayeredWindowAttributes(still.window, COLORREF(0), 255, LWA_ALPHA)?;
    Ok(still)
}

unsafe fn hold(options: &Options, quit: HANDLE, wake: HANDLE, world: &World) -> bool {
    let mut checks = 0;
    loop {
        let woke = MsgWaitForMultipleObjects(Some(&[quit, wake]), false, if checks > 0 { 1000 } else { INFINITE }, QS_ALLINPUT);
        if woke == WAIT_OBJECT_0 { return true; }
        if woke == WAIT_FAILED { return false; }
        let mut message = MSG::default();
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&message); }
        if SPOILT.swap(false, Relaxed) { return false; }
        if woke.0 == WAIT_OBJECT_0.0 + 1 { checks = 5; } else if woke == WAIT_TIMEOUT { checks -= 1; } else { continue; }

        if !(settings::PAUSED.load(Relaxed) || world.software) || settings::single() != world.chosen { return false; }
        if light(options) != world.light { return false; }
        if world.stills.iter().any(|s| !IsWindow(Some(s.window)).as_bool()) || !monitors().into_iter().eq(world.stills.iter().map(|s| s.area)) { return false; }
        let Ok(home) = find_home() else { continue };
        keep_above_wallpaper(home, &world.stills.iter().map(|s| s.window).collect::<Vec<_>>());
    }
}

unsafe fn preview(options: &Options, file: &str) -> Result<()> {
    let canvas = *share_out(&monitors(), options.each).0.first().ok_or_else(|| Error::from(E_FAIL))?;
    let (width, height) = ((canvas.area.right - canvas.area.left) as u32, (canvas.area.bottom - canvas.area.top) as u32);
    let gpu = set_up_gpu(options)?;
    let mut lamp = Lamp::new(canvas, options.blobs, 1);
    lamp.run(options.at.unwrap_or(0.).min(3600.) + 45., None);
    let mut bmp = b"BM".to_vec();
    for v in [54 + width * height * 4, 0, 54, 40, width, (height as i32).wrapping_neg() as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] { bmp.extend(v.to_le_bytes()); }
    capture(&gpu, &lamp, canvas.area, canvas, options.at.unwrap_or_else(clock), options, Look::now(options), light(options), |pixels, row| {
        for line in pixels.chunks(row) { bmp.extend_from_slice(&line[..width as usize * 4]); }
        Ok(())
    })?;
    std::fs::write(file, bmp).map_err(|e| Error::new(E_FAIL, e.to_string()))
}

unsafe fn monitors() -> Vec<RECT> {
    unsafe extern "system" fn add(_: HMONITOR, _: HDC, area: *mut RECT, list: LPARAM) -> BOOL {
        (*(list.0 as *mut Vec<RECT>)).push(*area);
        true.into()
    }
    let mut list = Vec::new();
    let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut list as *mut _ as isize));
    list
}

fn share_out(areas: &[RECT], each: bool) -> (Vec<Canvas>, Vec<usize>) {
    let mut order: Vec<usize> = (0..areas.len()).collect();
    order.sort_by_key(|&i| (areas[i].left, areas[i].top));
    let (mut canvases, mut places) = (Vec::<Canvas>::new(), vec![0; areas.len()]);
    for i in order {
        let a = areas[i];
        let near = |x: i32, y: i32| (x - y).abs() * 50 <= a.bottom - a.top;
        let row = canvases.iter().position(|c| !each && near(c.area.right, a.left) && near(c.area.top, a.top) && near(c.area.bottom, a.bottom));
        places[i] = row.unwrap_or(canvases.len());
        match row {
            Some(k) => { let c = &mut canvases[k].area; *c = RECT { left: c.left.min(a.left), top: c.top.min(a.top), right: c.right.max(a.right), bottom: c.bottom.max(a.bottom) }; }
            None => canvases.push(Canvas { area: a }),
        }
    }
    (canvases, places)
}

fn contains(outer: &RECT, inner: &RECT) -> bool {
    outer.left <= inner.left && outer.top <= inner.top && outer.right >= inner.right && outer.bottom >= inner.bottom
}

struct Cover { area: RECT, solid: bool }

unsafe fn windows() -> Vec<Cover> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        let list = &mut *(list.0 as *mut Vec<Cover>);
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() { return true.into(); }
        let style = WINDOW_EX_STYLE(GetWindowLongW(window, GWL_EXSTYLE) as u32);
        if style.contains(WS_EX_LAYERED) || style.contains(WS_EX_TRANSPARENT) || class_is(window, "Progman") || class_is(window, "WorkerW") { return true.into(); }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, 4);
        let mut area = RECT::default();
        if cloaked == 0 && DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut area as *mut _ as *mut c_void, size_of::<RECT>() as u32).is_ok() {
            list.push(Cover { area, solid: !style.contains(WS_EX_NOREDIRECTIONBITMAP) });
        }
        true.into()
    }
    let mut list: Vec<Cover> = Vec::new();
    let _ = EnumWindows(Some(add), LPARAM(&mut list as *mut _ as isize));
    list
}

fn hidden(area: RECT, windows: &[Cover]) -> bool {
    let mut left = vec![area];
    for w in windows.iter().filter(|w| w.solid).map(|w| w.area) {
        left = left.into_iter().flat_map(|r| {
            let (top, bottom) = (w.top.clamp(r.top, r.bottom), w.bottom.clamp(r.top, r.bottom));
            [
                RECT { bottom: top, ..r }, RECT { top: bottom, ..r },
                RECT { top, bottom, right: w.left.clamp(r.left, r.right), ..r }, RECT { top, bottom, left: w.right.clamp(r.left, r.right), ..r },
            ]
        }).filter(|r| r.right > r.left && r.bottom > r.top).collect();
        if left.is_empty() { return true; }
    }
    false
}

unsafe fn work_area(area: RECT) -> RECT {
    let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if GetMonitorInfoW(MonitorFromRect(&area, MONITOR_DEFAULTTONEAREST), &mut about).as_bool() { about.rcWork } else { area }
}

unsafe fn class_is(window: HWND, name: &str) -> bool {
    let mut text = [0u16; 64];
    let length = GetClassNameW(window, &mut text) as usize;
    String::from_utf16_lossy(&text[..length]) == name
}

unsafe fn keep_above_wallpaper(home: Home, ours: &[HWND]) {
    let Some(icons) = home.icons else { return };
    let mut child = GetWindow(home.parent, GW_CHILD);
    let mut seen = 0;
    while let Ok(window) = child {
        if ours.contains(&window) { seen += 1; }
        if seen < ours.len() && class_is(window, "WorkerW") {
            for &w in ours { let _ = SetWindowPos(w, Some(icons), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
            return;
        }
        child = GetWindow(window, GW_HWNDNEXT);
    }
}

unsafe fn locked() -> bool {
    match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) {
        Ok(desktop) => { let _ = CloseDesktop(desktop); false }
        Err(_) => true,
    }
}

unsafe fn light(options: &Options) -> bool { options.light.or_else(settings::light).unwrap_or_else(|| light_mode()) }

unsafe fn light_mode() -> bool { light_taskbar(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize")) }

unsafe fn light_taskbar(key: PCWSTR) -> bool {
    let (mut value, mut size) = (0u32, 4u32);
    let found = RegGetValueW(HKEY_CURRENT_USER, key, w!("SystemUsesLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut value as *mut _ as *mut _), Some(&mut size));
    found.is_ok() && value != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(left: i32, top: i32, width: i32, height: i32) -> RECT { RECT { left, top, right: left + width, bottom: top + height } }

    fn arrangements() -> Vec<(&'static str, Vec<RECT>, Vec<usize>)> {
        vec![
            ("one", vec![area(0, 0, 1920, 1080)], vec![0]),
            ("three in a row, main in the middle", vec![area(0, 0, 2560, 1440), area(-2560, 0, 2560, 1440), area(2560, 0, 2560, 1440)], vec![0, 0, 0]),
            ("two a few pixels out of line", vec![area(0, 0, 1920, 1080), area(1920, 12, 1920, 1080)], vec![0, 0]),
            ("same height, different widths", vec![area(0, 0, 3440, 1440), area(3440, 0, 2560, 1440)], vec![0, 0]),
            ("one above the other", vec![area(0, 0, 2560, 1440), area(0, -1440, 2560, 1440)], vec![1, 0]),
            ("two by two", vec![area(0, 0, 1920, 1080), area(1920, 0, 1920, 1080), area(0, 1080, 1920, 1080), area(1920, 1080, 1920, 1080)], vec![0, 0, 1, 1]),
            ("laptop beside a big screen", vec![area(0, 0, 3840, 2160), area(3840, 900, 1920, 1200)], vec![0, 1]),
            ("upright beside wide", vec![area(0, 0, 2560, 1440), area(2560, -600, 1440, 2560)], vec![0, 1]),
            ("different sizes between a pair", vec![area(0, 0, 1920, 1080), area(1920, -360, 2560, 1440), area(4480, 0, 1920, 1080)], vec![0, 1, 2]),
        ]
    }

    #[test]
    fn the_background_follows_the_taskbar_and_not_the_apps() {
        use windows::Win32::System::Registry::*;
        let key = w!("Software\\WaxtopThemeTest");
        let set = |name: PCWSTR, value: u32| unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_DWORD.0, Some(&value as *const _ as *const _), 4).ok().unwrap() };
        set(w!("AppsUseLightTheme"), 1);
        let missing = unsafe { light_taskbar(key) };
        set(w!("SystemUsesLightTheme"), 0);
        let dark = unsafe { light_taskbar(key) };
        set(w!("SystemUsesLightTheme"), 1);
        set(w!("AppsUseLightTheme"), 0);
        let light = unsafe { light_taskbar(key) };
        unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, key); }
        assert_eq!((missing, dark, light), (false, false, true));
    }

    #[test]
    fn monitors_in_line_share_a_lamp_and_others_have_their_own() {
        for (name, areas, wanted) in arrangements() {
            let (canvases, places) = share_out(&areas, false);
            assert_eq!(places, wanted, "{name}");
            for (a, &p) in areas.iter().zip(&places) { assert!(contains(&canvases[p].area, a), "{name}"); }
            let (canvases, places) = share_out(&areas, true);
            assert!(canvases.len() == areas.len() && areas.iter().zip(&places).all(|(a, &p)| canvases[p].area == *a), "{name}");
        }
        assert!(share_out(&[], false).0.is_empty());
    }

    #[test]
    fn lamps_of_every_shape_keep_going() {
        for (width, height) in [(1080, 1920), (1440, 3440), (1024, 768), (1920, 1080), (5120, 1440), (15360, 1440)] {
            let canvas = Canvas { area: area(0, 0, width, height) };
            let mut lamp = Lamp::new(canvas, 16, 7);
            lamp.run(300., None);
            let wide = canvas.wide();
            let loose = lamp.far.blobs.iter().chain(&lamp.near.blobs).filter(|b| b.x.is_finite() && b.x > -0.1 && b.x < wide + 0.1 && b.y > 0.1 && b.y < 0.9).count();
            assert!(loose >= 2, "{width}x{height}: {loose} floating");
            for scale in LEVELS { lamp.picture(0., Look { colour: [1., 0.3, 0.2], spread: 1. }, canvas.area, scale); }
        }
    }

    #[test]
    #[ignore]
    fn pictures() {
        unsafe {
            let folder = std::env::var("PICTURES").unwrap();
            let options = Options { lap: 0., blobs: 16, classic: false, each: false, mouse: false, fps: 30., light: None, at: Some(0.), quality: None, card: None };
            let gpu = set_up_gpu(&options).unwrap();
            for (n, (name, areas, _)) in arrangements().into_iter().enumerate() {
                let (canvases, places) = share_out(&areas, false);
                let lamps: Vec<Lamp> = canvases.iter().enumerate().map(|(i, &c)| { let mut l = Lamp::new(c, 16, i as u64 + 3); l.run(100., None); l }).collect();
                for (i, (a, &p)) in areas.iter().zip(&places).enumerate() {
                    capture(&gpu, &lamps[p], *a, canvases[p], 0., &options, Look::now(&options), false, |pixels, row| {
                        let mut raw = Vec::new();
                        for line in pixels.chunks(row).step_by(8) { for x in line[..(a.right - a.left) as usize * 4].chunks(32) { raw.extend_from_slice(&x[..4]); } }
                        std::fs::write(format!("{folder}/{n}_{i}_{}_{}_{}_{}.raw", a.left, a.top, a.right - a.left, a.bottom - a.top), raw).unwrap();
                        Ok(())
                    }).unwrap();
                }
                println!("{n} {name}");
            }
        }
    }

    #[test]
    #[ignore]
    fn windows_10_desktop() {
        unsafe extern "system" fn plain(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(window, message, w, l) }
        unsafe {
            register_classes();
            let instance = GetModuleHandleW(None).unwrap().into();
            for name in [w!("WorkerW"), w!("SHELLDLL_DefView")] { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), hInstance: instance, lpszClassName: name, ..Default::default() }); }
            let all = monitors().into_iter().reduce(|a, b| RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) }).unwrap();
            let top = |x, y, width, height| CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("WorkerW"), None, WS_POPUP | WS_CLIPCHILDREN, x, y, width, height, None, None, Some(instance), None).unwrap();
            let (host, behind) = (top(all.left, all.top, 1, 1), top(all.left, all.top, all.right - all.left, all.bottom - all.top));
            CreateWindowExW(Default::default(), w!("SHELLDLL_DefView"), None, WS_CHILD, 0, 0, 1, 1, Some(host), None, Some(instance), None).unwrap();
            for window in [host, behind] { SetWindowPos(window, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW).unwrap(); }
            let _ = SetWindowPos(FindWindowW(w!("Progman"), None).unwrap(), Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            let home = find_old_home(behind).unwrap();
            assert!(home.parent == behind && home.host == host && home.icons.is_none());

            let options = Options { lap: 0., blobs: 16, classic: false, each: false, mouse: false, fps: 30., light: None, at: None, quality: None, card: std::env::var("CARD").ok().and_then(|v| v.parse().ok()) };
            let mut world = World::new(&options);
            let quit = CreateEventW(None, true, false, None).unwrap();
            let wake = CreateEventW(None, false, false, None).unwrap();
            settings::WAKE.store(wake.0 as usize, Relaxed);
            let late = quit.0 as usize;
            std::thread::spawn(move || {
                let pause = |on: bool| { settings::PAUSED.store(on, Relaxed); settings::wake(); };
                std::thread::sleep(Duration::from_secs(11));
                pause(true);
                std::thread::sleep(Duration::from_secs(5));
                pause(false);
                std::thread::sleep(Duration::from_secs(4));
                let _ = SetEvent(HANDLE(late as *mut _));
            });
            assert!(matches!(show_lamp(&options, quit, &mut world, home), Ok(End::Paused)));
            println!("paused with {} stills, quality level {}", world.stills.len(), world.quality.level);
            assert!(!hold(&options, quit, wake, &world));
            assert!(matches!(show_lamp(&options, quit, &mut world, home), Ok(End::Quit)));
            assert!(world.stills.is_empty());
            for window in [host, behind] { let _ = DestroyWindow(window); }
        }
    }

    #[test]
    fn hidden_only_when_nothing_shows() {
        let area = RECT { left: 0, top: 0, right: 100, bottom: 100 };
        let cover = |left, top, right, bottom, solid| Cover { area: RECT { left, top, right, bottom }, solid };
        assert!(!hidden(area, &[]));
        assert!(hidden(area, &[cover(-8, -8, 108, 108, true)]));
        assert!(!hidden(area, &[cover(0, 0, 100, 100, false)]));
        assert!(hidden(area, &[cover(0, 0, 50, 100, true), cover(50, 0, 100, 60, true), cover(40, 60, 100, 100, true)]));
        assert!(!hidden(area, &[cover(0, 0, 50, 100, true), cover(51, 0, 100, 100, true)]));
        assert!(!hidden(area, &[cover(200, 0, 300, 100, true), cover(0, 1, 100, 100, true)]));
    }

    #[test]
    #[ignore]
    fn speed() {
        unsafe {
            let area = RECT { left: 2560, top: 0, right: 5120, bottom: 1440 };
            let canvas = Canvas { area: RECT { left: 0, top: 0, right: 7680, bottom: 1440 } };
            let options = Options { lap: 0., blobs: 16, classic: false, each: false, mouse: false, fps: 60., light: None, at: Some(0.), quality: None, card: std::env::var("CARD").ok().and_then(|v| v.parse().ok()) };
            let gpu = set_up_gpu(&options).unwrap();
            let mut about = D3D11_TEXTURE2D_DESC {
                Width: 2560, Height: 1440, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32, ..Default::default()
            };
            let (mut target, mut copy, mut view) = (None, None, None);
            gpu.device.CreateTexture2D(&about, None, Some(&mut target)).unwrap();
            (about.Usage, about.BindFlags, about.CPUAccessFlags, about.Width, about.Height) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, 1, 1);
            gpu.device.CreateTexture2D(&about, None, Some(&mut copy)).unwrap();
            let (target, copy, one) = (target.unwrap(), copy.unwrap(), D3D11_BOX { left: 0, top: 0, front: 0, right: 1, bottom: 1, back: 1 });
            gpu.device.CreateRenderTargetView(&target, None, Some(&mut view)).unwrap();
            let view = view.unwrap();
            let mut lamp = Lamp::new(canvas, 16, 1);
            lamp.run(60., None);
            for round in 0..4 {
                let began = Instant::now();
                for _ in 0..1500 { paint(&gpu, &view, 1., &lamp, area, canvas, 0., &options, Look::now(&options), false); }
                gpu.context.CopySubresourceRegion(&copy, 0, 0, 0, 0, &target, 0, Some(&one));
                let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                gpu.context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut map)).unwrap();
                gpu.context.Unmap(&copy, 0);
                println!("round {round}: {:.3} ms a frame", began.elapsed().as_secs_f64() / 1.5);
            }
            let began = Instant::now();
            lamp.run(60., None);
            println!("physics: {:.4} ms a frame", began.elapsed().as_secs_f64() / 3.6);
        }
    }
}
