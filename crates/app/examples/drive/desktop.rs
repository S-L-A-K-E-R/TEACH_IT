//! Hands and eyes for the end-to-end check.

use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::thread::sleep;
use std::time::Duration;
use teach_core::brush::BrushKind;
use teach_core::color::{rgb, Color};
use teach_core::geom::{pt, IRect, Point};
use teach_it::class::Class;
use teach_it::settings::Settings;
use teach_it::windows::events::{Role, CLASS};
use teach_it::windows::screen::monitors;
use teach_ui::flower::Petal;
use teach_ui::glass::MARGIN;
use teach_ui::{panel, toolbar, Action, Model, PanelKind, Shot, Summary, Surface, Tool};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::CreateSolidBrush;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::System::Ole::{CF_DIB, CF_HDROP};
use windows_sys::Win32::System::ProcessStatus::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Input::Pointer::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Background of the pretend chat.
pub const PAPER: Color = rgb(200, 225, 245);

static PASTES: AtomicU32 = AtomicU32::new(0);
static CLICKS: AtomicU32 = AtomicU32::new(0);

pub fn chat_pastes() -> u32 {
    PASTES.load(SeqCst)
}

pub fn chat_clicks() -> u32 {
    CLICKS.load(SeqCst)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn prepare() {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// Waits while keeping the pretend chat window alive.
pub fn wait(ms: u64) {
    for _ in 0..ms.div_ceil(5) {
        unsafe {
            let mut msg: MSG = zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        sleep(Duration::from_millis(5));
    }
}

unsafe extern "system" fn chat(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_KEYDOWN if w == VK_V as usize && GetKeyState(VK_CONTROL as i32) < 0 => {
            PASTES.fetch_add(1, SeqCst);
        }
        WM_LBUTTONDOWN => {
            CLICKS.fetch_add(1, SeqCst);
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

/// Stands in for Teams: a large window that counts clicks and pastes.
pub fn open_chat() {
    unsafe {
        let class = wide("PretendChat");
        let color = PAPER.r as u32 | ((PAPER.g as u32) << 8) | ((PAPER.b as u32) << 16);
        let info = WNDCLASSW {
            lpfnWndProc: Some(chat),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: class.as_ptr(),
            hbrBackground: CreateSolidBrush(color),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..zeroed()
        };
        RegisterClassW(&info);
        let a = monitors()[0].area;
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("Pretend chat").as_ptr(),
            WS_POPUP | WS_VISIBLE,
            a.x0,
            a.y0,
            a.width(),
            a.height(),
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        SetForegroundWindow(h);
    }
}

fn mouse(at: Point, flags: MOUSE_EVENT_FLAGS, data: i32) {
    unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let mut i: INPUT = zeroed();
        i.r#type = INPUT_MOUSE;
        i.Anonymous.mi = MOUSEINPUT {
            dx: ((at.x + 0.5) * 65536.0 / w as f32) as i32,
            dy: ((at.y + 0.5) * 65536.0 / h as f32) as i32,
            mouseData: data as _,
            dwFlags: flags | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE,
            time: 0,
            dwExtraInfo: 0,
        };
        SendInput(1, &i, size_of::<INPUT>() as i32);
    }
    wait(8);
}

pub fn move_to(p: Point) {
    mouse(p, 0, 0);
}

pub fn wheel(notches: i32) {
    unsafe {
        let mut p = zeroed();
        GetCursorPos(&mut p);
        let at = pt(p.x as f32, p.y as f32);
        mouse(at, MOUSEEVENTF_WHEEL, notches * WHEEL_DELTA as i32);
    }
}

pub fn drag(points: &[Point]) {
    mouse(points[0], 0, 0);
    mouse(points[0], MOUSEEVENTF_LEFTDOWN, 0);
    for p in points {
        mouse(*p, 0, 0);
    }
    mouse(points[points.len() - 1], MOUSEEVENTF_LEFTUP, 0);
    wait(120);
}

pub fn click(p: Point) {
    drag(&[p, p]);
}

/// Presses keys together, then lets go.
pub fn keys(list: &[VIRTUAL_KEY]) {
    let send = |vk: VIRTUAL_KEY, up: bool| unsafe {
        let mut i: INPUT = zeroed();
        i.r#type = INPUT_KEYBOARD;
        i.Anonymous.ki = KEYBDINPUT {
            wVk: vk,
            wScan: 0,
            dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
            time: 0,
            dwExtraInfo: 0,
        };
        SendInput(1, &i, size_of::<INPUT>() as i32);
    };
    for k in list {
        send(*k, false);
    }
    wait(30);
    for k in list.iter().rev() {
        send(*k, true);
    }
    wait(300);
}

pub fn shortcut(digit: char) {
    keys(&[VK_CONTROL, VK_SHIFT, digit as u16]);
}

/// One stroke of a synthetic pen whose pressure grows along the way.
pub fn pen_stroke(points: &[Point]) -> bool {
    unsafe {
        let device = CreateSyntheticPointerDevice(PT_PEN, 1, POINTER_FEEDBACK_NONE);
        if device.is_null() {
            return false;
        }
        let mut ok = true;
        for (i, p) in points.iter().enumerate() {
            let mut pen: POINTER_PEN_INFO = zeroed();
            pen.pointerInfo.pointerType = PT_PEN;
            pen.pointerInfo.ptPixelLocation = POINT {
                x: p.x as i32,
                y: p.y as i32,
            };
            let touching = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT;
            pen.pointerInfo.pointerFlags = match i {
                0 => POINTER_FLAG_DOWN | touching,
                _ if i + 1 == points.len() => POINTER_FLAG_UP,
                _ => POINTER_FLAG_UPDATE | touching,
            };
            pen.penMask = PEN_MASK_PRESSURE;
            pen.pressure = (100 + 900 * i / points.len()) as u32;
            let mut info: POINTER_TYPE_INFO = zeroed();
            info.r#type = PT_PEN;
            info.Anonymous.penInfo = pen;
            ok &= InjectSyntheticPointerInput(device, &info, 1) != 0;
            wait(8);
        }
        DestroySyntheticPointerDevice(device);
        wait(150);
        ok
    }
}

/// Where one of the app's windows is, if it is visible.
pub fn window(role: Role) -> Option<IRect> {
    let class = wide(CLASS);
    unsafe {
        let mut h = null_mut();
        loop {
            h = FindWindowExW(null_mut(), h, class.as_ptr(), null());
            if h.is_null() {
                return None;
            }
            if GetWindowLongPtrW(h, GWLP_USERDATA) == role as isize && IsWindowVisible(h) != 0 {
                let mut r = zeroed();
                GetWindowRect(h, &mut r);
                return Some(IRect::new(r.left, r.top, r.right, r.bottom));
            }
        }
    }
}

fn model() -> Model {
    let petal = Petal {
        hue: 0.0,
        depth: 0.5,
        vivid: 1.0,
    };
    Model {
        tool: Tool::Pointer,
        surface: Surface::Screen,
        popup: None,
        pinned: vec![],
        dark_board: true,
        collapsed: false,
        brush: BrushKind::Pen,
        size: 5.0,
        smoothing: 0.5,
        clean_shapes: true,
        color: petal.color(),
        petal,
        recent: vec![],
        can_undo: false,
        can_redo: false,
        hidden_from_share: true,
        screens: monitors().len(),
        screen: 0,
        summary: Default::default(),
    }
}

/// Middle of a toolbar button on the screen.
pub fn button(action: Action) -> Point {
    let model = model();
    let scale = monitors()[0].scale;
    let r = window(Role::Toolbar).expect("toolbar");
    let y = toolbar::anchor(&model, action);
    pt(r.x0 as f32, r.y0 as f32) + pt(MARGIN + toolbar::WIDTH / 2.0, MARGIN + y) * scale
}

/// The class in progress, as the app would find it after a crash.
pub fn class() -> Class {
    Class::parse(std::fs::read(data_file("class.json")).ok())
}

/// Where to click in the open summary panel to get something done.
pub fn summary_button(event: panel::Event) -> Point {
    let mut model = model();
    let shots = class().shots().to_vec();
    model.summary.page = shots.len().saturating_sub(1) / Summary::PER_PAGE;
    model.summary.shots = shots
        .iter()
        .map(|s| Shot {
            small: None,
            kept: s.kept,
        })
        .collect();
    let size = panel::size(&model, PanelKind::Summary);
    let inside = |p: &Point| panel::press(&model, PanelKind::Summary, *p).0 == Some(event);
    let found: Vec<Point> = (0..size.y as i32)
        .step_by(3)
        .flat_map(|y| {
            (0..size.x as i32)
                .step_by(3)
                .map(move |x| pt(x as f32, y as f32))
        })
        .filter(inside)
        .collect();
    let middle = found[found.len() / 2];
    let r = window(Role::Summary).expect("summary panel");
    pt(r.x0 as f32, r.y0 as f32) + (middle + pt(MARGIN, MARGIN)) * monitors()[0].scale
}

fn clipboard(format: u32) -> Option<Vec<u8>> {
    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return None;
        }
        let block = GetClipboardData(format);
        let data = (!block.is_null()).then(|| {
            let p = GlobalLock(block) as *const u8;
            let v = std::slice::from_raw_parts(p, GlobalSize(block)).to_vec();
            GlobalUnlock(block);
            v
        });
        CloseClipboard();
        data
    }
}

pub fn clipboard_png() -> Option<Vec<u8>> {
    clipboard(unsafe { RegisterClipboardFormatW(wide("PNG").as_ptr()) })
}

pub fn clipboard_has_bitmap() -> bool {
    clipboard(CF_DIB as u32).is_some_and(|d| d.len() > 1000)
}

pub fn clipboard_has_files() -> bool {
    clipboard(CF_HDROP as u32).is_some_and(|d| d.len() > 30)
}

pub fn data_file(name: &str) -> PathBuf {
    let folder = std::env::var("APPDATA").expect("APPDATA");
    Path::new(&folder).join("TeachIt").join(name)
}

pub struct App(Child);

impl App {
    pub fn start(exe: &str, settings: &Settings) -> App {
        std::fs::create_dir_all(data_file("")).unwrap();
        std::fs::write(data_file("settings.json"), settings.to_json()).unwrap();
        let _ = std::fs::remove_file(data_file("board.json"));
        let _ = std::fs::remove_file(data_file("class.json"));
        let app = Command::new(exe).spawn().expect("the app starts");
        wait(2000);
        App(app)
    }

    /// Private memory in megabytes, and processor seconds used so far.
    pub fn usage(&self) -> (f32, f32) {
        unsafe {
            let access = PROCESS_QUERY_INFORMATION | PROCESS_VM_READ;
            let h = OpenProcess(access, 0, self.0.id());
            let mut m: PROCESS_MEMORY_COUNTERS_EX = zeroed();
            m.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            GetProcessMemoryInfo(h, &mut m as *mut _ as *mut _, m.cb);
            let mut t: [FILETIME; 4] = zeroed();
            let [a, b, kernel, user] = &mut t;
            GetProcessTimes(h, a, b, kernel, user);
            CloseHandle(h);
            let seconds = |f: &FILETIME| {
                (((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64) as f32 / 1e7
            };
            let memory = m.PrivateUsage as f32 / 1_048_576.0;
            (memory, seconds(kernel) + seconds(user))
        }
    }

    /// Closes the app the way a person does.
    pub fn quit(&mut self) -> bool {
        click(button(Action::Quit));
        click(button(Action::Quit));
        wait(800);
        let gone = self.0.try_wait().ok().flatten().is_some();
        if !gone {
            let _ = self.0.kill();
        }
        gone
    }
}
