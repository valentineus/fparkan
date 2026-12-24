#![allow(unsafe_code)]
//! The live Win32 calls of the Ngi32.dll renderer, shared by the startup
//! model ([`super::dx7::Dx7`]) and the frame methods ([`super::ngi_com`]).
//!
//! Every function takes the full HWND of the game window; the Ngi32 state
//! holds its low 32 bits (.data 0x3a49c), which is all a Win32 HWND carries.
//! Metrics and the desktop depth are read under the DPI-unaware thread
//! context: the original is a DPI-unaware 32-bit process and sees them so.
//! On other systems the calls are explicit errors: the profile is a Windows
//! machine's.

#[cfg(windows)]
mod imp {
    use std::ffi::CString;

    use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        ClientToScreen, GetDC, GetDeviceCaps, ReleaseDC, BITSPIXEL, HDC,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExA, RegQueryValueExA, HKEY, HKEY_CURRENT_USER,
    };
    use windows_sys::Win32::System::SystemInformation::{GetVersionExA, OSVERSIONINFOA};
    use windows_sys::Win32::UI::HiDpi::{
        GetDpiForWindow, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_UNAWARE,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ClipCursor, GetClientRect, GetDesktopWindow, GetForegroundWindow, GetSystemMetrics,
        GetWindowRect,
    };

    /// Runs `call` under DPI_AWARENESS_CONTEXT_UNAWARE and restores the
    /// thread's context.
    fn unaware<T>(call: impl FnOnce() -> T) -> T {
        // SAFETY: SetThreadDpiAwarenessContext takes a predefined context
        // value and returns the previous one, which is restored below.
        let previous = unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_UNAWARE) };
        let result = call();
        if !previous.is_null() {
            // SAFETY: `previous` is the context the thread had before.
            unsafe { SetThreadDpiAwarenessContext(previous) };
        }
        result
    }

    fn rect(rect: [i32; 4]) -> RECT {
        RECT {
            left: rect[0],
            top: rect[1],
            right: rect[2],
            bottom: rect[3],
        }
    }

    pub(in super::super) fn get_tick_count() -> u32 {
        // SAFETY: GetTickCount has no arguments or memory preconditions.
        unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount() }
    }

    pub(in super::super) fn get_client_rect(window: isize, out: &mut [i32; 4]) -> u32 {
        let mut client = rect(*out);
        // SAFETY: `window` is the live game window and `client` a local RECT.
        let result = unsafe { GetClientRect(window as HWND, &mut client) };
        *out = [client.left, client.top, client.right, client.bottom];
        result as u32
    }

    pub(in super::super) fn get_window_rect(window: isize, out: &mut [i32; 4]) -> u32 {
        let mut bounds = rect(*out);
        // SAFETY: `window` is the live game window and `bounds` a local RECT.
        let result = unsafe { GetWindowRect(window as HWND, &mut bounds) };
        *out = [bounds.left, bounds.top, bounds.right, bounds.bottom];
        result as u32
    }

    pub(in super::super) fn client_to_screen(window: isize, point: &mut [i32; 2]) -> u32 {
        let mut screen = POINT {
            x: point[0],
            y: point[1],
        };
        // SAFETY: `window` is the live game window and `screen` a local POINT.
        let result = unsafe { ClientToScreen(window as HWND, &mut screen) };
        *point = [screen.x, screen.y];
        result as u32
    }

    pub(in super::super) fn clip_cursor(clip: &[i32; 4]) -> u32 {
        let clip = rect(*clip);
        // SAFETY: `clip` is a local RECT that outlives the call.
        unsafe { ClipCursor(&clip) as u32 }
    }

    /// ClipCursor(NULL): the cursor moves freely again.
    pub(in super::super) fn release_cursor_clip() {
        // SAFETY: a null rectangle is the documented release of the clip.
        unsafe { ClipCursor(std::ptr::null()) };
    }

    /// The window's DPI (96 at 100% scaling).
    pub(in super::super) fn get_dpi_for_window(window: isize) -> u32 {
        // SAFETY: `window` is the live game window.
        unsafe { GetDpiForWindow(window as HWND) }
    }

    pub(in super::super) fn get_active_window() -> isize {
        // SAFETY: GetActiveWindow has no arguments.
        unsafe { GetActiveWindow() as isize }
    }

    // Ngi32.dll RVA 0xc25e.
    pub(in super::super) fn get_foreground_window() -> isize {
        // SAFETY: GetForegroundWindow has no arguments.
        unsafe { GetForegroundWindow() as isize }
    }

    // Ngi32.dll RVA 0xc268.
    pub(in super::super) fn get_desktop_window() -> isize {
        // SAFETY: GetDesktopWindow has no arguments.
        unsafe { GetDesktopWindow() as isize }
    }

    pub(in super::super) fn get_system_metrics(index: u32) -> u32 {
        // SAFETY: GetSystemMetrics has no memory arguments.
        unaware(|| unsafe { GetSystemMetrics(index as i32) as u32 })
    }

    pub(in super::super) fn get_dc(window: isize) -> isize {
        // SAFETY: `window` is the live game window (or 0, the screen).
        unsafe { GetDC(window as HWND) as isize }
    }

    pub(in super::super) fn get_device_caps(dc: isize, index: u32) -> u32 {
        // SAFETY: `dc` is a device context GetDC returned and that is not
        // released yet.
        unaware(|| unsafe { GetDeviceCaps(dc as HDC, index as i32) as u32 })
    }

    pub(in super::super) fn release_dc(window: isize, dc: isize) -> u32 {
        // SAFETY: `dc` was returned by GetDC for `window`.
        unsafe { ReleaseDC(window as HWND, dc as HDC) as u32 }
    }

    /// The primary desktop as SM_CXSCREEN, SM_CYSCREEN and the screen DC's
    /// BITSPIXEL, all DPI-unaware.
    pub(in super::super) fn desktop() -> (u32, u32, u32) {
        let width = get_system_metrics(0);
        let height = get_system_metrics(1);
        let dc = get_dc(0);
        let bits = get_device_caps(dc, BITSPIXEL);
        release_dc(0, dc);
        (width, height, bits)
    }

    pub(in super::super) fn get_version_ex_a(info: &mut [u32; 0x94 / 4]) -> u32 {
        let mut version = OSVERSIONINFOA {
            dwOSVersionInfoSize: info[0],
            ..OSVERSIONINFOA::default()
        };
        // SAFETY: `version` is a local OSVERSIONINFOA whose size field is set.
        let result = unsafe { GetVersionExA(&mut version) } as u32;
        info[1] = version.dwMajorVersion;
        info[2] = version.dwMinorVersion;
        info[3] = version.dwBuildNumber;
        info[4] = version.dwPlatformId;
        for (k, chunk) in version.szCSDVersion.chunks(4).enumerate() {
            info[5 + k] = u32::from_le_bytes([
                chunk[0] as u8,
                chunk[1] as u8,
                chunk[2] as u8,
                chunk[3] as u8,
            ]);
        }
        result
    }

    /// RegOpenKeyExA(HKEY_CURRENT_USER, `sub_key`, 0, `sam`): the status and
    /// the opened key.
    pub(in super::super) fn reg_open_current_user(sub_key: &[u8], sam: u32) -> (u32, usize) {
        let name = CString::new(sub_key).expect("registry key name without NUL");
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: `name` is NUL-terminated and `key` a local HKEY.
        let status =
            unsafe { RegOpenKeyExA(HKEY_CURRENT_USER, name.as_ptr().cast(), 0, sam, &mut key) };
        (status, key as usize)
    }

    /// RegQueryValueExA into `data`, whose length is the size passed in.
    pub(in super::super) fn reg_query_value(
        key: usize,
        name: &[u8],
        kind: Option<&mut u32>,
        data: &mut [u8],
        size: &mut u32,
    ) -> u32 {
        let name = CString::new(name).expect("registry value name without NUL");
        let kind = kind.map_or(std::ptr::null_mut(), |kind| kind as *mut u32);
        // SAFETY: `key` is an open key, `name` NUL-terminated, `data` holds
        // `*size` bytes and `kind` is null or a live u32.
        unsafe {
            RegQueryValueExA(
                key as HKEY,
                name.as_ptr().cast(),
                std::ptr::null(),
                kind,
                data.as_mut_ptr(),
                size,
            )
        }
    }

    pub(in super::super) fn reg_close_key(key: usize) -> u32 {
        // SAFETY: `key` is an open key that is closed once.
        unsafe { RegCloseKey(key as HKEY) }
    }
}

#[cfg(not(windows))]
mod imp {
    fn unsupported(call: &str) -> ! {
        panic!("{call}: the Ngi32.dll device profile is a Windows machine's")
    }

    pub(in super::super) fn get_tick_count() -> u32 {
        unsupported("Terrain.dll RVA 0x27d39: GetTickCount")
    }

    pub(in super::super) fn get_client_rect(_: isize, _: &mut [i32; 4]) -> u32 {
        unsupported("GetClientRect")
    }
    pub(in super::super) fn get_window_rect(_: isize, _: &mut [i32; 4]) -> u32 {
        unsupported("GetWindowRect")
    }
    pub(in super::super) fn client_to_screen(_: isize, _: &mut [i32; 2]) -> u32 {
        unsupported("ClientToScreen")
    }
    pub(in super::super) fn clip_cursor(_: &[i32; 4]) -> u32 {
        unsupported("ClipCursor")
    }
    /// Never reached: the live ClipCursor that arms it is an error here.
    pub(in super::super) fn release_cursor_clip() {}
    pub(in super::super) fn get_dpi_for_window(_: isize) -> u32 {
        unsupported("GetDpiForWindow")
    }
    pub(in super::super) fn get_active_window() -> isize {
        unsupported("GetActiveWindow")
    }
    pub(in super::super) fn get_foreground_window() -> isize {
        unsupported("Ngi32.dll RVA 0xc25e: GetForegroundWindow")
    }
    pub(in super::super) fn get_desktop_window() -> isize {
        unsupported("Ngi32.dll RVA 0xc268: GetDesktopWindow")
    }
    pub(in super::super) fn get_system_metrics(_: u32) -> u32 {
        unsupported("GetSystemMetrics")
    }
    pub(in super::super) fn get_dc(_: isize) -> isize {
        unsupported("GetDC")
    }
    pub(in super::super) fn get_device_caps(_: isize, _: u32) -> u32 {
        unsupported("GetDeviceCaps")
    }
    pub(in super::super) fn release_dc(_: isize, _: isize) -> u32 {
        unsupported("ReleaseDC")
    }
    pub(in super::super) fn desktop() -> (u32, u32, u32) {
        unsupported("GetSystemMetrics")
    }
    pub(in super::super) fn get_version_ex_a(_: &mut [u32; 0x94 / 4]) -> u32 {
        unsupported("GetVersionExA")
    }
    pub(in super::super) fn reg_open_current_user(_: &[u8], _: u32) -> (u32, usize) {
        unsupported("RegOpenKeyExA")
    }
    pub(in super::super) fn reg_query_value(
        _: usize,
        _: &[u8],
        _: Option<&mut u32>,
        _: &mut [u8],
        _: &mut u32,
    ) -> u32 {
        unsupported("RegQueryValueExA")
    }
    pub(in super::super) fn reg_close_key(_: usize) -> u32 {
        unsupported("RegCloseKey")
    }
}

pub(super) use imp::*;
