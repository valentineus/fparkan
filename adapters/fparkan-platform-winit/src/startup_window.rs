//! A responsive Windows startup window that does not depend on the game renderer.

use std::{cell::Cell, io, mem, ptr, sync::mpsc, thread};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

const SET_STAGE: u32 = WM_APP + 1;
const WIDTH: i32 = 510;
const HEIGHT: i32 = 182;

/// Keeps a startup window on its own message loop until the game can present.
pub struct StartupWindow {
    handle: usize,
    thread: Option<thread::JoinHandle<()>>,
}

impl StartupWindow {
    /// Opens the window at the first stage. Stage strings must describe real work.
    pub fn open(subtitle: &str, stages: &[&str]) -> io::Result<Self> {
        if stages.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "no startup stages",
            ));
        }
        let subtitle = subtitle.encode_utf16().collect();
        let stages = stages
            .iter()
            .map(|stage| stage.encode_utf16().collect())
            .collect();
        let (ready, receiver) = mpsc::sync_channel(0);
        let thread = thread::Builder::new()
            .name("startup-window".into())
            .spawn(move || {
                show(
                    State {
                        stage: Cell::new(0),
                        subtitle,
                        stages,
                    },
                    ready,
                );
            })?;
        match receiver.recv() {
            Ok(Ok(handle)) => Ok(Self {
                handle,
                thread: Some(thread),
            }),
            result => {
                let _ = thread.join();
                Err(result
                    .ok()
                    .and_then(Result::err)
                    .unwrap_or_else(|| io::Error::other("startup window did not initialize")))
            }
        }
    }

    /// Displays the given zero-based stage.
    pub fn set_stage(&self, stage: usize) {
        // SAFETY: PostMessage accepts a window handle from another thread. The
        // message carries an integer only and is ignored if the window closed.
        unsafe { PostMessageW(self.handle as HWND, SET_STAGE, stage, 0) };
    }
}

impl Drop for StartupWindow {
    fn drop(&mut self) {
        // SAFETY: WM_CLOSE destroys the window on its owning thread. No buffer
        // crosses the thread boundary.
        unsafe { PostMessageW(self.handle as HWND, WM_CLOSE, 0, 0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct State {
    stage: Cell<usize>,
    subtitle: Vec<u16>,
    stages: Vec<Vec<u16>>,
}

fn show(state: State, ready: mpsc::SyncSender<io::Result<usize>>) {
    let class_name: Vec<_> = "FParkanStartup\0".encode_utf16().collect();
    let title: Vec<_> = "FParkan — загрузка миссии\0".encode_utf16().collect();
    // SAFETY: The class and window belong to this thread. The creation strings
    // stay alive through their calls, and `state` outlives all window messages.
    unsafe {
        let instance = GetModuleHandleW(ptr::null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            lpszClassName: class_name.as_ptr(),
            ..mem::zeroed()
        };
        if RegisterClassW(&class) == 0 {
            let _ = ready.send(Err(io::Error::last_os_error()));
            return;
        }
        let window = CreateWindowExW(
            WS_EX_APPWINDOW,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_BORDER,
            (GetSystemMetrics(SM_CXSCREEN) - WIDTH) / 2,
            (GetSystemMetrics(SM_CYSCREEN) - HEIGHT) / 2,
            WIDTH,
            HEIGHT,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            (&state as *const State).cast(),
        );
        if window.is_null() {
            let _ = ready.send(Err(io::Error::last_os_error()));
        } else {
            ShowWindow(window, SW_SHOW);
            UpdateWindow(window);
            if ready.send(Ok(window as usize)).is_ok() {
                let mut message: MSG = mem::zeroed();
                while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            if IsWindow(window) != 0 {
                DestroyWindow(window);
            }
        }
        UnregisterClassW(class_name.as_ptr(), instance);
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    stage: WPARAM,
    data: LPARAM,
) -> LRESULT {
    // SAFETY: Win32 supplies CREATESTRUCTW for WM_NCCREATE. The userdata points
    // to the thread-local State from `show` until destruction.
    unsafe {
        match message {
            WM_NCCREATE => {
                let create = &*(data as *const CREATESTRUCTW);
                SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
            }
            WM_PAINT | SET_STAGE => {
                let state = GetWindowLongPtrW(window, GWLP_USERDATA) as *const State;
                if let Some(state) = state.as_ref() {
                    if message == SET_STAGE {
                        if stage < state.stages.len() && stage > state.stage.get() {
                            state.stage.set(stage);
                            InvalidateRect(window, ptr::null(), 0);
                        }
                    } else {
                        draw(window, state);
                    }
                    return 0;
                }
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(window, message, stage, data)
    }
}

fn draw(window: HWND, state: &State) {
    // SAFETY: Called on WM_PAINT for this thread's window. Every brush and font
    // is deleted after drawing, and BeginPaint/EndPaint delimit the borrowed DC.
    unsafe {
        let mut paint: PAINTSTRUCT = mem::zeroed();
        let dc = BeginPaint(window, &mut paint);
        if !dc.is_null() {
            let area = RECT {
                left: 0,
                top: 0,
                right: WIDTH,
                bottom: HEIGHT,
            };
            let fill = |rect: &RECT, color| {
                let brush = CreateSolidBrush(color);
                if !brush.is_null() {
                    FillRect(dc, rect, brush);
                    DeleteObject(brush);
                }
            };
            fill(&area, 0x211a13);
            SetBkMode(dc, TRANSPARENT as i32);
            let font_face: Vec<_> = "Segoe UI\0".encode_utf16().collect();
            let line = |text: &[u16], y, size: i32, weight, color| {
                let font = CreateFontW(
                    -size,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    font_face.as_ptr(),
                );
                let previous = if font.is_null() {
                    ptr::null_mut()
                } else {
                    SelectObject(dc, font)
                };
                SetTextColor(dc, color);
                let mut rect = RECT {
                    left: 30,
                    top: y,
                    right: WIDTH - 30,
                    bottom: y + size + 12,
                };
                DrawTextW(
                    dc,
                    text.as_ptr(),
                    text.len() as i32,
                    &mut rect,
                    DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
                if !font.is_null() {
                    if !previous.is_null() {
                        SelectObject(dc, previous);
                    }
                    DeleteObject(font);
                }
            };
            let title: Vec<_> = "Загрузка миссии".encode_utf16().collect();
            line(&title, 26, 27, 600, 0xf1ede5);
            line(&state.subtitle, 64, 14, 400, 0xbeb3a6);
            line(&state.stages[state.stage.get()], 109, 17, 400, 0xf1ede5);
            let count = state.stages.len() as i32;
            let span = WIDTH - 60;
            for index in 0..count {
                let color = match (index as usize).cmp(&state.stage.get()) {
                    std::cmp::Ordering::Less => 0x8e9684,
                    std::cmp::Ordering::Equal => 0x59bce3,
                    std::cmp::Ordering::Greater => 0x493c30,
                };
                let rect = RECT {
                    left: 30 + span * index / count,
                    top: 145,
                    right: 30 + span * (index + 1) / count - 4,
                    bottom: 149,
                };
                fill(&rect, color);
            }
        }
        EndPaint(window, &paint);
    }
}
