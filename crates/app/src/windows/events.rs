//! Turns window messages into a queue of plain events.
//!
//! The system may call a window procedure in the middle of our own calls. So
//! the procedure never touches the app: it only notes what happened, and the
//! main loop deals with it once the system is done.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::mem::zeroed;
use std::ptr::null_mut;
use teach_core::geom::{pt, Point};
use teach_ui::glass::MARGIN;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Input::Pointer::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: &str = "TeachItLayer";
/// Sent by a second copy of the app: show yourself, then it closes.
pub const WM_WAKE: u32 = WM_APP + 1;
/// Sent by a background job that is done.
pub const WM_JOB_DONE: u32 = WM_APP + 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(isize)]
pub enum Role {
    Canvas = 1,
    Toolbar,
    Pens,
    Colors,
    Board,
    Summary,
    Tip,
    Toast,
    Picker,
    Loupe,
}

impl Role {
    fn of(hwnd: HWND) -> Option<Role> {
        use Role::*;
        let id = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
        [
            Canvas, Toolbar, Pens, Colors, Board, Summary, Tip, Toast, Picker, Loupe,
        ]
        .into_iter()
        .find(|r| *r as isize == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug)]
pub enum Phase {
    Down(MouseButton),
    Move,
    Up(MouseButton),
    Cancel,
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    /// Mouse or pen over one of our windows. `at` is in window pixels,
    /// `screen` in desktop pixels.
    Pointer {
        role: Role,
        phase: Phase,
        at: Point,
        screen: (i32, i32),
        pressure: Option<f32>,
        eraser: bool,
        shift: bool,
        alt: bool,
        down: bool,
        /// How many samples measured after this one follow at once.
        more: u32,
    },
    Leave(Role),
    Wheel {
        notches: f32,
        ctrl: bool,
        screen: (i32, i32),
    },
    Key {
        vk: u16,
        down: bool,
        ctrl: bool,
        shift: bool,
    },
    Char(char),
    Hotkey(i32),
    Timer(usize),
    ScreensChanged,
    SessionEnding,
    Wake,
    JobDone,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static CURSOR: Cell<HCURSOR> = const { Cell::new(null_mut()) };
    static HIGH_SURROGATE: Cell<u16> = const { Cell::new(0) };
    /// The pen or finger that is drawing; others are ignored meanwhile.
    static DRAWING: Cell<Option<u32>> = const { Cell::new(None) };
    /// The last mouse position used: x, y and the system's time.
    static LAST_MOVE: Cell<(i32, i32, u32)> = const { Cell::new((0, 0, 0)) };
}

pub fn next() -> Option<Event> {
    QUEUE.with_borrow_mut(VecDeque::pop_front)
}

fn push(e: Event) {
    QUEUE.with_borrow_mut(|q| q.push_back(e));
}

/// The pointer shown over the drawing layer.
pub fn set_canvas_cursor(cursor: HCURSOR) {
    CURSOR.set(cursor);
}

fn is_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(vk as i32) < 0 }
}

fn low(l: isize) -> i32 {
    (l & 0xFFFF) as i16 as i32
}

fn high(l: isize) -> i32 {
    ((l >> 16) & 0xFFFF) as i16 as i32
}

fn mouse(hwnd: HWND, role: Role, phase: Phase, l: LPARAM, down: bool) {
    let (x, y) = (low(l), high(l));
    let mut p = POINT { x, y };
    unsafe { ClientToScreen(hwnd, &mut p) };
    let sample = |(sx, sy): (i32, i32), more: usize| {
        let (dx, dy) = (sx - p.x, sy - p.y);
        push(Event::Pointer {
            role,
            phase,
            at: pt((x + dx) as f32 + 0.5, (y + dy) as f32 + 0.5),
            screen: (sx, sy),
            pressure: None,
            eraser: false,
            shift: is_down(VK_SHIFT),
            alt: is_down(VK_MENU),
            down,
            more: more as u32,
        });
    };
    if role == Role::Canvas {
        let time = unsafe { GetMessageTime() } as u32;
        if down && matches!(phase, Phase::Move) {
            let missed = missed_moves(p, time);
            for (i, at) in missed.iter().enumerate() {
                sample(*at, missed.len() - i);
            }
        }
        LAST_MOVE.set((p.x, p.y, time));
    }
    sample((p.x, p.y), 0);
}

/// Windows merges mouse moves when it is busy, which would turn curves into
/// corners. It remembers them though: these are the ones since the last move.
fn missed_moves(now: POINT, time: u32) -> Vec<(i32, i32)> {
    const MOST: usize = 64;
    let last = LAST_MOVE.get();
    unsafe {
        let current = MOUSEMOVEPOINT {
            x: now.x & 0xFFFF,
            y: now.y & 0xFFFF,
            time,
            dwExtraInfo: 0,
        };
        let mut seen: [MOUSEMOVEPOINT; MOST] = zeroed();
        let n = GetMouseMovePointsEx(
            std::mem::size_of::<MOUSEMOVEPOINT>() as u32,
            &current,
            seen.as_mut_ptr(),
            MOST as i32,
            GMMP_USE_DISPLAY_POINTS,
        );
        // Newest first. Screens left of the main one give negative numbers
        // that arrive cut to 16 bits.
        let place = |p: &MOUSEMOVEPOINT| (p.x as i16 as i32, p.y as i16 as i32);
        let seen = &seen[..n.clamp(0, MOST as i32) as usize];
        if seen.first().map(place) != Some((now.x, now.y)) {
            return Vec::new();
        }
        let mut missed: Vec<(i32, i32)> = seen[1..]
            .iter()
            .take_while(|p| {
                let (x, y) = place(p);
                (x, y, p.time) != last && p.time.wrapping_sub(last.2) < 1000
            })
            .map(place)
            .collect();
        missed.reverse();
        missed
    }
}

/// Pen and touch. Returns false to let the system turn it into mouse input.
fn pen(hwnd: HWND, role: Role, msg: u32, w: WPARAM) -> bool {
    if role != Role::Canvas {
        return false;
    }
    let id = (w & 0xFFFF) as u32;
    unsafe {
        let mut kind = 0;
        if GetPointerType(id, &mut kind) == 0 || (kind != PT_PEN && kind != PT_TOUCH) {
            return false;
        }
        match (msg, DRAWING.get()) {
            // A second finger, or the palm next to the pen.
            (_, Some(other)) if other != id => return true,
            (WM_POINTERDOWN, _) => DRAWING.set(Some(id)),
            _ => {}
        }
        let drawing = DRAWING.get() == Some(id);
        let mut samples: Vec<POINTER_PEN_INFO> = Vec::new();
        if kind == PT_PEN {
            // Everything the tablet measured since the last message.
            let mut count = 0;
            GetPointerPenInfoHistory(id, &mut count, null_mut());
            samples.resize(count.clamp(1, 256) as usize, zeroed());
            count = samples.len() as u32;
            if GetPointerPenInfoHistory(id, &mut count, samples.as_mut_ptr()) == 0 {
                return false;
            }
            samples.truncate(count as usize);
            samples.reverse();
        } else {
            let mut one: POINTER_PEN_INFO = zeroed();
            if GetPointerInfo(id, &mut one.pointerInfo) == 0 {
                return false;
            }
            samples.push(one);
        }
        let last = samples.len().saturating_sub(1);
        for (i, s) in samples.iter().enumerate() {
            let info = &s.pointerInfo;
            let mut p = info.ptPixelLocation;
            let screen = (p.x, p.y);
            ScreenToClient(hwnd, &mut p);
            let phase = match msg {
                WM_POINTERDOWN if i == last => Phase::Down(MouseButton::Left),
                WM_POINTERUP if i == last => Phase::Up(MouseButton::Left),
                WM_POINTERCAPTURECHANGED => Phase::Cancel,
                _ => Phase::Move,
            };
            let has_pressure = kind == PT_PEN && s.penMask & PEN_MASK_PRESSURE != 0;
            push(Event::Pointer {
                role,
                phase,
                at: pt(p.x as f32 + 0.5, p.y as f32 + 0.5),
                screen,
                pressure: has_pressure.then_some(s.pressure as f32 / 1024.0),
                eraser: s.penFlags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0,
                shift: is_down(VK_SHIFT),
                alt: is_down(VK_MENU),
                down: drawing,
                more: (last - i) as u32,
            });
        }
        if matches!(msg, WM_POINTERUP | WM_POINTERCAPTURECHANGED) {
            DRAWING.set(None);
        }
        true
    }
}

pub(super) unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    let Some(role) = Role::of(hwnd) else {
        return DefWindowProcW(hwnd, msg, w, l);
    };
    let button = |msg: u32| match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK => MouseButton::Left,
        WM_RBUTTONDOWN | WM_RBUTTONUP | WM_RBUTTONDBLCLK => MouseButton::Right,
        _ => MouseButton::Middle,
    };
    match msg {
        // The shadow around the glass is not part of it: whoever starts to
        // draw there means to draw.
        WM_NCHITTEST if !matches!(role, Role::Canvas | Role::Picker) => {
            let mut r = zeroed();
            GetWindowRect(hwnd, &mut r);
            let edge = (MARGIN * GetDpiForWindow(hwnd) as f32 / 96.0) as i32;
            let (x, y) = (low(l), high(l));
            let inside = x >= r.left + edge
                && x < r.right - edge
                && y >= r.top + edge
                && y < r.bottom - edge;
            if inside {
                HTCLIENT as LRESULT
            } else {
                HTTRANSPARENT as LRESULT
            }
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK
        | WM_MBUTTONDBLCLK => {
            SetCapture(hwnd);
            mouse(hwnd, role, Phase::Down(button(msg)), l, true);
            0
        }
        WM_MOUSEMOVE => {
            let held = w & (0x0001 | 0x0002 | 0x0010) != 0;
            if role != Role::Canvas {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track);
            }
            mouse(hwnd, role, Phase::Move, l, held);
            0
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            mouse(hwnd, role, Phase::Up(button(msg)), l, false);
            if w & (0x0001 | 0x0002 | 0x0010) == 0 {
                ReleaseCapture();
            }
            0
        }
        WM_CAPTURECHANGED => {
            // After a normal release nothing is in progress and this is moot.
            mouse(hwnd, role, Phase::Cancel, 0, false);
            0
        }
        WM_MOUSELEAVE => {
            push(Event::Leave(role));
            0
        }
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERCAPTURECHANGED
            if pen(hwnd, role, msg, w) =>
        {
            0
        }
        WM_MOUSEWHEEL => {
            push(Event::Wheel {
                notches: high(w as isize) as f32 / WHEEL_DELTA as f32,
                ctrl: w & 0x0008 != 0,
                screen: (low(l), high(l)),
            });
            0
        }
        WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP
            if role == Role::Canvas || role == Role::Picker =>
        {
            let alt = is_down(VK_MENU);
            push(Event::Key {
                vk: w as u16,
                down: matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN),
                // AltGr arrives as Ctrl+Alt and types characters.
                ctrl: is_down(VK_CONTROL) && !alt,
                shift: is_down(VK_SHIFT),
            });
            // Alt alone would open a window menu we do not have; Alt+F4 and
            // Alt+Tab stay with the system.
            if msg == WM_SYSKEYUP && w == VK_MENU as usize {
                0
            } else {
                DefWindowProcW(hwnd, msg, w, l)
            }
        }
        WM_CHAR => {
            let unit = w as u16;
            if (0xD800..0xDC00).contains(&unit) {
                HIGH_SURROGATE.set(unit);
            } else {
                let units = [HIGH_SURROGATE.take(), unit];
                let units = if units[0] == 0 { &units[1..] } else { &units };
                for c in char::decode_utf16(units.iter().copied()).flatten() {
                    push(Event::Char(c));
                }
            }
            0
        }
        WM_SETCURSOR => {
            match role {
                Role::Canvas => SetCursor(CURSOR.get()),
                Role::Picker => SetCursor(null_mut()),
                _ => SetCursor(LoadCursorW(null_mut(), IDC_ARROW)),
            };
            1
        }
        WM_MOUSEACTIVATE if role != Role::Canvas && role != Role::Picker => {
            MA_NOACTIVATE as LRESULT
        }
        WM_HOTKEY => {
            push(Event::Hotkey(w as i32));
            0
        }
        WM_TIMER => {
            push(Event::Timer(w));
            0
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE if role == Role::Toolbar => {
            push(Event::ScreensChanged);
            0
        }
        WM_WAKE => {
            push(Event::Wake);
            0
        }
        WM_JOB_DONE => {
            push(Event::JobDone);
            0
        }
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION if role == Role::Toolbar => {
            if w != 0 {
                push(Event::SessionEnding);
            }
            0
        }
        // Closing from the system (Alt+F4) must go through saving.
        WM_CLOSE => {
            push(Event::Key {
                vk: VK_ESCAPE,
                down: true,
                ctrl: false,
                shift: false,
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}
