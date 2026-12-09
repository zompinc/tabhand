//! The Windows side of native input: `SendInput` for the pointer and keyboard,
//! and the checks around it.

// Every call here is Win32 FFI; each unsafe block says why it is sound.
#![expect(
    unsafe_code,
    reason = "Win32 input and window APIs are only reachable through FFI"
)]

use std::{mem::size_of, sync::Once, time::Duration};

use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, POINT},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        StationsAndDesktops::{
            CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, GetUserObjectInformationW,
            OpenInputDesktop, UOI_NAME,
        },
        SystemInformation::GetTickCount,
    },
    UI::{
        HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
        Input::KeyboardAndMouse::{
            GetLastInputInfo, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS,
            KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, LASTINPUTINFO, MOUSE_EVENT_FLAGS,
            MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
            MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, SendInput, VIRTUAL_KEY,
        },
        WindowsAndMessaging::{
            GA_ROOT, GetAncestor, GetCursorPos, GetForegroundWindow, GetSystemMetrics,
            GetWindowThreadProcessId, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
            SM_YVIRTUALSCREEN, WindowFromPoint,
        },
    },
};

use super::Point;

/// Physical pixels from here on: without this, Windows scales every
/// coordinate this process sees or sends by the display's scale factor.
fn dpi_aware() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: a process-wide setting with no pointers; failing (already set)
        // leaves whatever awareness the process has.
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
    });
}

/// A process's parent, from a snapshot of the process list.
pub fn parent_of(pid: u32) -> Option<u32> {
    // SAFETY: the snapshot handle is checked and closed here, and the entry
    // is a sized PROCESSENTRY32W for the calls to fill in.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0),
            ..Default::default()
        };
        let mut found = None;
        let mut more = Process32FirstW(snapshot, &raw mut entry).is_ok();
        while more {
            if entry.th32ProcessID == pid {
                found = Some(entry.th32ParentProcessID);
                break;
            }
            more = Process32NextW(snapshot, &raw mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

/// How long since the last keyboard or pointer input, from anyone, injected
/// input included.
pub fn idle() -> Duration {
    let mut info = LASTINPUTINFO {
        cbSize: u32::try_from(size_of::<LASTINPUTINFO>()).unwrap_or(0),
        dwTime: 0,
    };
    // SAFETY: `info` is a valid, sized LASTINPUTINFO for the call to fill in.
    let ok = unsafe { GetLastInputInfo(&raw mut info) }.as_bool();
    if !ok {
        return Duration::ZERO;
    }
    // SAFETY: no arguments.
    let now = unsafe { GetTickCount() };
    Duration::from_millis(u64::from(now.wrapping_sub(info.dwTime)))
}

/// Whether the input desktop is something other than the user's: the lock
/// screen, a UAC prompt, or no desktop this process may read.
pub fn locked() -> bool {
    // SAFETY: the handle is checked, read and closed here.
    unsafe {
        let Ok(desktop) =
            OpenInputDesktop(DESKTOP_CONTROL_FLAGS::default(), false, DESKTOP_READOBJECTS)
        else {
            return true;
        };
        let mut name = [0u16; 64];
        let mut needed = 0u32;
        let read = GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            u32::try_from(size_of::<[u16; 64]>()).unwrap_or(0),
            Some(&raw mut needed),
        )
        .is_ok();
        let _ = CloseDesktop(desktop);
        if !read {
            return true;
        }
        let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        !String::from_utf16_lossy(&name[..end]).eq_ignore_ascii_case("Default")
    }
}

/// The process owning the window in front.
pub fn foreground_pid() -> Option<u32> {
    // SAFETY: no arguments; a null window is handled below.
    let window = unsafe { GetForegroundWindow() };
    pid_of(window)
}

/// The process owning the top-level window at a screen point.
pub fn pid_at(point: Point) -> Option<u32> {
    dpi_aware();
    // SAFETY: plain value arguments.
    let window = unsafe {
        WindowFromPoint(POINT {
            x: point.x,
            y: point.y,
        })
    };
    // SAFETY: GetAncestor accepts any window handle, null included.
    let root = unsafe { GetAncestor(window, GA_ROOT) };
    pid_of(root)
}

fn pid_of(window: windows::Win32::Foundation::HWND) -> Option<u32> {
    if window.is_invalid() {
        return None;
    }
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out pointer.
    unsafe { GetWindowThreadProcessId(window, Some(&raw mut pid)) };
    (pid != 0).then_some(pid)
}

pub fn cursor() -> Option<Point> {
    dpi_aware();
    let mut point = POINT::default();
    // SAFETY: `point` is a valid out pointer.
    unsafe { GetCursorPos(&raw mut point) }
        .ok()
        .map(|()| Point {
            x: point.x,
            y: point.y,
        })
}

fn send(inputs: &[INPUT]) -> bool {
    // SAFETY: the slice and the size of one element describe valid INPUTs.
    let sent = unsafe { SendInput(inputs, i32::try_from(size_of::<INPUT>()).unwrap_or(0)) };
    usize::try_from(sent).is_ok_and(|n| n == inputs.len())
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// A screen point as `SendInput`'s absolute coordinates: 0 to 65535 across
/// the whole virtual desktop.
fn normalized(point: Point) -> (i32, i32) {
    // SAFETY: plain value arguments.
    let (left, top, width, height) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(2),
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(2),
        )
    };
    let scale = |offset: i32, size: i32| {
        i32::try_from((i64::from(offset) * 65535 + i64::from(size - 1) / 2) / i64::from(size - 1))
            .unwrap_or(0)
    };
    (scale(point.x - left, width), scale(point.y - top, height))
}

pub fn move_to(point: Point) -> bool {
    dpi_aware();
    let (dx, dy) = normalized(point);
    send(&[mouse(
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        dx,
        dy,
    )])
}

pub fn left_button(down: bool) -> bool {
    let flag = if down {
        MOUSEEVENTF_LEFTDOWN
    } else {
        MOUSEEVENTF_LEFTUP
    };
    send(&[mouse(flag, 0, 0)])
}

fn key_input(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// A virtual key, down or up.
pub fn key(vk: u16, down: bool) -> bool {
    let flags = if down {
        KEYBD_EVENT_FLAGS(0)
    } else {
        KEYEVENTF_KEYUP
    };
    send(&[key_input(vk, 0, flags)])
}

/// One character typed as text, whatever the keyboard layout: each of its
/// UTF-16 units as a Unicode key.
pub fn type_char(ch: char) -> bool {
    let mut units = [0u16; 2];
    ch.encode_utf16(&mut units).iter().all(|&unit| {
        send(&[
            key_input(0, unit, KEYEVENTF_UNICODE),
            key_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
        ])
    })
}

/// Windows puts a locked or secure screen on another desktop, which
/// `locked` sees; no other program's hold on the input needs checking.
pub fn grabbed(_pointer: bool) -> Option<&'static str> {
    None
}

/// Nothing to undo after typing on Windows.
pub fn end_keys() {}

/// Native input always runs on Windows.
pub fn unavailable() -> Option<String> {
    None
}
