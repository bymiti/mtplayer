//! The Windows side of a session. Two low-level hooks see the keyboard and mouse while the
//! emulator's window is in front, and a click-through window on top of it shows the key map.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DT_CENTER, DT_NOCLIP, DT_SINGLELINE, DT_VCENTER,
    DeleteObject, DrawTextW, EndPaint, FW_BOLD, FillRect, InvalidateRect, PAINTSTRUCT, RoundRect,
    SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::BOOL;

use crate::key::{Key, linux_code};
use crate::keymap::Point;
use crate::session::{Session, Sink};
use crate::{Error, Result};

/// The overlay's background, which Windows leaves out. No mark uses this color.
const CLEAR: COLORREF = 0x0003_0201;
const TICK: u32 = 10;

static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);

/// What the hooks share with the message loop. Everything runs on one thread.
struct Desk {
    session: Box<dyn Controls>,
    frame: HWND,
    screen: RECT,
    in_front: bool,
    started: Instant,
    /// Mouse movement that has not been sent yet.
    look: (i32, i32),
    cursor: Option<Point>,
}

/// A session without its sink's type, which a thread-local can't name.
trait Controls {
    fn key(&mut self, now: Duration, key: Key, code: Option<i32>, down: bool) -> bool;
    fn cursor(&mut self, now: Duration, at: Point);
    fn look(&mut self, now: Duration, dx: f32, dy: f32);
    fn is_looking(&self) -> bool;
    fn tick(&mut self, now: Duration);
    fn release(&mut self, now: Duration);
    fn overlay(&self) -> (Vec<(String, Point)>, String);
    fn close(self: Box<Self>, now: Duration);
}

impl<S: Sink> Controls for Session<S> {
    fn key(&mut self, now: Duration, key: Key, code: Option<i32>, down: bool) -> bool {
        self.key(now, key, code, down)
    }
    fn cursor(&mut self, now: Duration, at: Point) {
        self.cursor(now, at);
    }
    fn look(&mut self, now: Duration, dx: f32, dy: f32) {
        self.look(now, dx, dy);
    }
    fn is_looking(&self) -> bool {
        self.is_looking()
    }
    fn tick(&mut self, now: Duration) {
        self.tick(now);
    }
    fn release(&mut self, now: Duration) {
        self.release(now);
    }
    fn overlay(&self) -> (Vec<(String, Point)>, String) {
        self.overlay()
    }
    fn close(self: Box<Self>, now: Duration) {
        drop((*self).close(now));
    }
}

type Marks = (Vec<(String, Point)>, String);

thread_local! {
    static DESK: RefCell<Option<Desk>> = const { RefCell::new(None) };
    static MARKS: RefCell<Marks> = const { RefCell::new((Vec::new(), String::new())) };
}

impl Desk {
    fn now(&self) -> Duration {
        self.started.elapsed()
    }

    fn contains(&self, at: POINT) -> bool {
        let r = &self.screen;
        (r.left..r.right).contains(&at.x) && (r.top..r.bottom).contains(&at.y)
    }

    fn point(&self, at: POINT) -> Point {
        let r = &self.screen;
        Point {
            x: (at.x - r.left) as f32 / (r.right - r.left).max(1) as f32,
            y: (at.y - r.top) as f32 / (r.bottom - r.top).max(1) as f32,
        }
    }

    /// Sends the latest mouse movement. Doing this once per tick keeps a fast mouse from
    /// flooding Android.
    fn flush_mouse(&mut self) {
        let now = self.now();
        if let Some(at) = self.cursor.take() {
            self.session.cursor(now, at);
        }
        let (dx, dy) = std::mem::take(&mut self.look);
        if (dx, dy) != (0, 0) {
            let height = (self.screen.bottom - self.screen.top).max(1) as f32;
            self.session
                .look(now, dx as f32 / height, dy as f32 / height);
        }
    }

    fn mouse(&mut self, message: u32, at: POINT, data: u32) -> bool {
        if message == WM_MOUSEMOVE {
            if self.session.is_looking() {
                let mut here = POINT { x: 0, y: 0 };
                // SAFETY: `here` is a valid pointer.
                unsafe { GetCursorPos(&mut here) };
                self.look.0 += at.x - here.x;
                self.look.1 += at.y - here.y;
                return true;
            }
            self.cursor = Some(self.point(at));
            return false;
        }
        let extra = match data >> 16 {
            1 => Key::MOUSE_4,
            _ => Key::MOUSE_5,
        };
        let (key, down) = match message {
            WM_LBUTTONDOWN => (Key::MOUSE_LEFT, true),
            WM_LBUTTONUP => (Key::MOUSE_LEFT, false),
            WM_RBUTTONDOWN => (Key::MOUSE_RIGHT, true),
            WM_RBUTTONUP => (Key::MOUSE_RIGHT, false),
            WM_MBUTTONDOWN => (Key::MOUSE_MIDDLE, true),
            WM_MBUTTONUP => (Key::MOUSE_MIDDLE, false),
            WM_XBUTTONDOWN => (extra, true),
            WM_XBUTTONUP => (extra, false),
            _ => return false,
        };
        let inside = self.contains(at);
        // A press outside Android belongs to the window's frame. A release always counts,
        // because the drag may have ended out there.
        if down && !inside && !self.session.is_looking() {
            return false;
        }
        if inside {
            self.cursor = Some(self.point(at));
        }
        self.flush_mouse();
        let taken = self.session.key(self.now(), key, None, down);
        taken && (inside || down)
    }

    fn keyboard(&mut self, event: &KBDLLHOOKSTRUCT, down: bool) -> bool {
        let Some(key) = Key::from_code(event.vkCode as u16) else {
            return false;
        };
        self.flush_mouse();
        let extended = event.flags & LLKHF_EXTENDED != 0;
        let code = linux_code(event.scanCode, extended);
        self.session.key(self.now(), key, code, down)
    }
}

/// Runs `act` if the emulator is in front. Returns whether to keep the event from others.
fn with_desk(act: impl FnOnce(&mut Desk) -> bool) -> bool {
    DESK.with(|desk| {
        // A hook can fire while the loop itself holds the desk, inside a Windows call.
        let Ok(mut desk) = desk.try_borrow_mut() else {
            return false;
        };
        let Some(desk) = desk.as_mut() else {
            return false;
        };
        // SAFETY: the call takes no arguments.
        if unsafe { GetForegroundWindow() } != desk.frame {
            return false;
        }
        act(desk)
    })
}

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION Windows passes a valid KBDLLHOOKSTRUCT.
        let event = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if with_desk(|desk| desk.keyboard(event, down)) {
            return 1;
        }
    }
    // SAFETY: the arguments are passed on unchanged.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn on_mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION Windows passes a valid MSLLHOOKSTRUCT.
        let event = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        if with_desk(|desk| desk.mouse(wparam as u32, event.pt, event.mouseData)) {
            return 1;
        }
    }
    // SAFETY: the arguments are passed on unchanged.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// Ends the loop on Ctrl+C, so that no finger stays on the screen.
unsafe extern "system" fn on_console_event(_: u32) -> BOOL {
    // SAFETY: posting to a thread takes no pointers.
    unsafe { PostThreadMessageW(MAIN_THREAD.load(Ordering::SeqCst), WM_QUIT, 0, 0) };
    // Closing the console ends the process when this returns, so give the loop time.
    std::thread::sleep(Duration::from_millis(500));
    1
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The emulator's window and the part of it that shows Android.
fn find_window(console_port: u16) -> Option<(HWND, HWND)> {
    struct Search {
        suffix: String,
        found: HWND,
    }
    unsafe extern "system" fn check(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: `search` is the pointer given to EnumWindows below, and it is still valid.
        let search = unsafe { &mut *(search as *mut Search) };
        let mut text = [0u16; 128];
        // SAFETY: the buffer and its length match.
        let length = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
        let title = String::from_utf16_lossy(&text[..length as usize]);
        if title.starts_with("Android Emulator - ") && title.ends_with(&search.suffix) {
            search.found = window;
            return 0;
        }
        1
    }
    let mut search = Search {
        suffix: format!(":{console_port}"),
        found: std::ptr::null_mut(),
    };
    let class = wide("subWin");
    // SAFETY: `search` outlives the call, and `class` ends with a zero.
    unsafe {
        EnumWindows(Some(check), &mut search as *mut Search as LPARAM);
        if search.found.is_null() {
            return None;
        }
        let none = std::ptr::null_mut();
        let screen = FindWindowExW(search.found, none, class.as_ptr(), std::ptr::null());
        (!screen.is_null()).then_some((search.found, screen))
    }
}

unsafe extern "system" fn paint(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message != WM_PAINT {
        // SAFETY: the arguments are passed on unchanged.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    let (marks, text) = MARKS.with(|marks| marks.borrow().clone());
    // SAFETY: every object is created here, selected only until it is replaced, and deleted.
    unsafe {
        let mut area: RECT = std::mem::zeroed();
        GetClientRect(window, &mut area);
        let mut info: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(window, &mut info);
        let clear = CreateSolidBrush(CLEAR);
        FillRect(dc, &area, clear);
        let size = (area.bottom / 36).clamp(12, 28);
        let face = wide("Segoe UI");
        // 3 turns smoothing off. Smoothed edges would mix with the background color.
        let font = CreateFontW(
            size,
            0,
            0,
            0,
            FW_BOLD as i32,
            0,
            0,
            0,
            0,
            0,
            0,
            3,
            0,
            face.as_ptr(),
        );
        let dark = CreateSolidBrush(0x0030_2020);
        let old_font = SelectObject(dc, font);
        let old_brush = SelectObject(dc, dark);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00ff_ffff);
        let label = |text: &str, x: i32, y: i32| {
            let half = (text.chars().count() as i32 * size / 3 + size / 2).max(size);
            let mut r = RECT {
                left: x - half,
                top: y - size,
                right: x + half,
                bottom: y + size,
            };
            RoundRect(dc, r.left, r.top, r.right, r.bottom, size, size);
            let flags = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP;
            DrawTextW(dc, wide(text).as_ptr(), -1, &mut r, flags);
        };
        for (name, at) in &marks {
            let x = (at.x * area.right as f32) as i32;
            label(name, x, (at.y * area.bottom as f32) as i32);
        }
        if !text.is_empty() {
            label(&text, area.right / 2, size + 4);
        }
        SelectObject(dc, old_font);
        SelectObject(dc, old_brush);
        for object in [font, dark, clear] {
            DeleteObject(object);
        }
        EndPaint(window, &info);
    }
    0
}

fn create_overlay() -> HWND {
    let class = wide("MTPlayerOverlay");
    // SAFETY: the class name outlives both calls, and `paint` has the right signature.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let mut info: WNDCLASSW = std::mem::zeroed();
        info.lpfnWndProc = Some(paint);
        info.hInstance = module;
        info.lpszClassName = class.as_ptr();
        RegisterClassW(&info);
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        let none = std::ptr::null_mut();
        let window = CreateWindowExW(
            style | WS_EX_TOPMOST,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            none,
            none,
            module,
            std::ptr::null(),
        );
        SetLayeredWindowAttributes(window, CLEAR, 170, LWA_COLORKEY | LWA_ALPHA);
        window
    }
}

/// Moves the overlay onto Android and redraws it if anything changed.
fn update_overlay(overlay: HWND, screen: RECT, marks: Option<Marks>) {
    let marks = marks.filter(|(marks, text)| !marks.is_empty() || !text.is_empty());
    // SAFETY: `overlay` is this thread's own window.
    unsafe {
        let Some(marks) = marks else {
            ShowWindow(overlay, SW_HIDE);
            return;
        };
        let changed = MARKS.with(|old| {
            let changed = *old.borrow() != marks;
            *old.borrow_mut() = marks;
            changed
        });
        let (width, height) = (screen.right - screen.left, screen.bottom - screen.top);
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        SetWindowPos(
            overlay,
            HWND_TOPMOST,
            screen.left,
            screen.top,
            width,
            height,
            flags,
        );
        if changed {
            InvalidateRect(overlay, std::ptr::null(), 0);
        }
    }
}

/// One turn of the clock. Returns false when the emulator's window is gone.
fn tick(android: HWND, overlay: HWND) -> bool {
    let state = DESK.with(|desk| {
        let mut desk = desk.borrow_mut();
        let desk = desk.as_mut()?;
        // SAFETY: a window that no longer exists only makes the calls fail.
        let (alive, in_front) = unsafe {
            let found = GetWindowRect(android, &mut desk.screen) != 0;
            (found, GetForegroundWindow() == desk.frame)
        };
        if !alive {
            return None;
        }
        let now = desk.now();
        if desk.in_front && !in_front {
            desk.session.release(now);
        }
        desk.in_front = in_front;
        desk.flush_mouse();
        desk.session.tick(now);
        Some((desk.screen, in_front.then(|| desk.session.overlay())))
    });
    // The desk is free again here, because a window call can run a hook.
    match state {
        Some((screen, marks)) => {
            update_overlay(overlay, screen, marks);
            true
        }
        None => false,
    }
}

/// Runs a session on the emulator with this console port, until its window closes or the
/// user presses Ctrl+C.
pub fn run<S: Sink + 'static>(console_port: u16, session: Session<S>) -> Result<()> {
    // SAFETY: the calls take no pointers that outlive them. The hooks and the timer belong to
    // this thread and are removed below.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (frame, android) = find_window(console_port)
            .ok_or_else(|| Error::Control("the emulator has no window".into()))?;
        MAIN_THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
        DESK.set(Some(Desk {
            session: Box::new(session),
            frame,
            screen: std::mem::zeroed(),
            in_front: false,
            started: Instant::now(),
            look: (0, 0),
            cursor: None,
        }));
        let overlay = create_overlay();
        let module = GetModuleHandleW(std::ptr::null());
        let hooks = [
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0),
            SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), module, 0),
        ];
        let hooked = hooks.iter().all(|hook| !hook.is_null());
        if hooked {
            SetConsoleCtrlHandler(Some(on_console_event), 1);
            SetTimer(std::ptr::null_mut(), 0, TICK, None);
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                if message.message == WM_TIMER && message.hwnd.is_null() {
                    if !tick(android, overlay) {
                        break;
                    }
                } else {
                    DispatchMessageW(&message);
                }
            }
        }
        for hook in hooks.into_iter().filter(|hook| !hook.is_null()) {
            UnhookWindowsHookEx(hook);
        }
        DestroyWindow(overlay);
        if let Some(desk) = DESK.take() {
            let now = desk.now();
            desk.session.close(now);
        }
        match hooked {
            true => Ok(()),
            false => Err(Error::Control(
                "Windows didn't let MTPlayer read the keys".into(),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::{Binding, KeyMap};
    use crate::mapper::Touch;
    use crate::session::Files;
    use std::rc::Rc;

    type Log = Rc<RefCell<Vec<Touch>>>;

    struct Recorder(Log);

    impl Sink for Recorder {
        fn touches(&mut self, touches: &[Touch]) {
            self.0.borrow_mut().extend(touches);
        }
        fn mirrored_key(&mut self, _: i32, _: bool) {}
    }

    /// A desk whose Android fills 1000x500 pixels at 100,200.
    fn desk(bindings: Vec<Binding>) -> (Desk, Log) {
        let dir = tempfile::tempdir().unwrap();
        let files = Files {
            keymap: dir.path().join("map.json"),
            operation: dir.path().join("operation.json"),
        };
        KeyMap { bindings }.save(&files.keymap).unwrap();
        let log = Log::default();
        let session = Session::new(files, 2.0, Recorder(log.clone())).unwrap();
        let desk = Desk {
            session: Box::new(session),
            frame: std::ptr::null_mut(),
            screen: RECT {
                left: 100,
                top: 200,
                right: 1100,
                bottom: 700,
            },
            in_front: true,
            started: Instant::now(),
            look: (0, 0),
            cursor: None,
        };
        (desk, log)
    }

    fn at(x: i32, y: i32) -> POINT {
        POINT { x, y }
    }

    fn press(code: u32, scan: u32) -> KBDLLHOOKSTRUCT {
        KBDLLHOOKSTRUCT {
            vkCode: code,
            scanCode: scan,
            flags: 0,
            time: 0,
            dwExtraInfo: 0,
        }
    }

    #[test]
    fn a_click_and_a_drag_land_where_the_cursor_is() {
        let (mut desk, log) = desk(vec![]);
        assert!(!desk.mouse(WM_LBUTTONDOWN, at(50, 50), 0), "the frame");
        assert!(!desk.mouse(WM_MOUSEMOVE, at(600, 450), 0));
        assert!(desk.mouse(WM_LBUTTONDOWN, at(600, 450), 0));
        desk.mouse(WM_MOUSEMOVE, at(1100, 450), 0);
        desk.mouse(WM_LBUTTONUP, at(1300, 450), 0);
        let log = log.borrow();
        assert_eq!((log[0].at.x, log[0].at.y), (0.5, 0.5));
        assert!(log[1].at.x > 0.99);
        assert!(!log.last().unwrap().down);
    }

    #[test]
    fn a_mapped_key_is_kept_from_the_emulator_and_others_pass() {
        let (mut desk, log) = desk(vec![Binding::Tap {
            key: Key::from_name("Space").unwrap(),
            at: Point { x: 0.9, y: 0.8 },
            turbo: false,
        }]);
        assert!(desk.keyboard(&press(0x20, 0x39), true));
        assert!(desk.keyboard(&press(0x20, 0x39), false));
        assert!(!desk.keyboard(&press(0x4b, 0x25), true));
        assert_eq!(log.borrow().len(), 2);
    }

    #[test]
    fn mouse_look_takes_the_movement_and_not_the_place() {
        let (mut desk, log) = desk(vec![Binding::Look {
            toggle: Key::from_name("`").unwrap(),
            at: Point { x: 0.5, y: 0.5 },
            sensitivity: 1.0,
        }]);
        desk.keyboard(&press(0xc0, 0x29), true);
        let mut here = at(0, 0);
        // SAFETY: `here` is a valid pointer.
        unsafe { GetCursorPos(&mut here) };
        assert!(desk.mouse(WM_MOUSEMOVE, at(here.x + 50, here.y), 0));
        desk.flush_mouse();
        assert_eq!(log.borrow().len(), 2);
        // 50 pixels are a tenth of the height, and so a twentieth of the width.
        assert!((log.borrow()[1].at.x - 0.55).abs() < 0.03);
    }
}
