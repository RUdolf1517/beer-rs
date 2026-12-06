use std::io;
use std::ptr;

use windows_sys::Win32::Foundation::{HANDLE, HWND, INVALID_HANDLE_VALUE, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::Console::{
    GetConsoleMode, GetConsoleWindow, GetStdHandle, SetConsoleMode, DISABLE_NEWLINE_AUTO_RETURN,
    ENABLE_PROCESSED_OUTPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_LBUTTON, VK_MENU, VK_RBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetCursorPos, GetForegroundWindow, GetWindowRect, IsIconic, IsWindow,
    IsWindowVisible, IsZoomed, SetWindowPos, GA_ROOT, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_NOZORDER,
};

use super::{NativeSample, Point};

pub struct OutputMode {
    handle: HANDLE,
    original: u32,
}

impl OutputMode {
    pub fn enable() -> io::Result<Self> {
        let handle = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        let mut original = 0;
        if handle.is_null()
            || handle == INVALID_HANDLE_VALUE
            || unsafe { GetConsoleMode(handle, &mut original) } == 0
        {
            return Err(io::Error::last_os_error());
        }

        let vt = original | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
        if unsafe { SetConsoleMode(handle, vt | DISABLE_NEWLINE_AUTO_RETURN) } == 0
            && unsafe { SetConsoleMode(handle, vt) } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { handle, original })
    }
}

impl Drop for OutputMode {
    fn drop(&mut self) {
        unsafe { SetConsoleMode(self.handle, self.original) };
    }
}

pub(super) struct Backend {
    target: HWND,
    drag: Option<Drag>,
    focused: bool,
    focus_change: Option<bool>,
}

struct Drag {
    cursor: Point,
    window: Point,
    submitted: Point,
}

impl Backend {
    pub(super) fn new() -> Self {
        let console = unsafe { GetConsoleWindow() };
        let target = if !console.is_null() && unsafe { IsWindowVisible(console) } != 0 {
            console
        } else {
            // A pseudoconsole has no visible HWND of its own.
            foreground_root()
        };
        Self {
            target,
            drag: None,
            focused: target == foreground_root(),
            focus_change: None,
        }
    }

    pub(super) fn sample(&mut self) -> Option<NativeSample> {
        let focused = !self.target.is_null() && foreground_root() == self.target;
        if focused != self.focused {
            self.focused = focused;
            self.focus_change = Some(focused);
        }

        let Some(rect) = self.rect() else {
            self.drag = None;
            return None;
        };

        let position = (
            rect.left
                .saturating_add(rect.right.saturating_sub(rect.left) / 2),
            rect.top
                .saturating_add(rect.bottom.saturating_sub(rect.top) / 2),
        );
        let mut sample = NativeSample {
            position,
            cursor: None,
        };
        if !focused {
            self.drag = None;
            return Some(sample);
        }

        let left_down = held(VK_LBUTTON);
        let right_down = held(VK_RBUTTON);
        let wants_drag = right_down || (left_down && held(VK_MENU));
        if !left_down && !right_down {
            self.drag = None;
            return Some(sample);
        }

        let immovable = fullscreen_or_maximized(self.target, &rect);
        let mut cursor = POINT::default();
        if unsafe { GetCursorPos(&mut cursor) } == 0 {
            self.drag = None;
            return Some(sample);
        }
        let cursor = (cursor.x, cursor.y);

        let within_window = within(&rect, cursor);
        if wants_drag && !immovable && (self.drag.is_some() || within_window) {
            let origin = (rect.left, rect.top);
            let drag = self.drag.get_or_insert(Drag {
                cursor,
                window: origin,
                submitted: origin,
            });
            let destination = (
                drag.window
                    .0
                    .saturating_add(cursor.0.saturating_sub(drag.cursor.0)),
                drag.window
                    .1
                    .saturating_add(cursor.1.saturating_sub(drag.cursor.1)),
            );
            if drag.submitted != destination {
                let moved = unsafe {
                    SetWindowPos(
                        self.target,
                        ptr::null_mut(),
                        destination.0,
                        destination.1,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                    )
                };
                if moved != 0 {
                    drag.submitted = destination;
                }
            }
            sample.cursor = Some(cursor);
        } else {
            self.drag = None;
            if left_down || (right_down && immovable) {
                sample.cursor = Some(cursor);
            }
        }
        Some(sample)
    }

    pub(super) fn take_focus_change(&mut self) -> Option<bool> {
        self.focus_change.take()
    }

    fn rect(&self) -> Option<RECT> {
        let mut rect = RECT::default();
        (!self.target.is_null()
            && unsafe { IsWindow(self.target) } != 0
            && unsafe { IsIconic(self.target) } == 0
            && unsafe { GetWindowRect(self.target, &mut rect) } != 0)
            .then_some(rect)
    }
}

fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

fn within(rect: &RECT, cursor: Point) -> bool {
    rect.left <= cursor.0 && cursor.0 < rect.right && rect.top <= cursor.1 && cursor.1 < rect.bottom
}

fn foreground_root() -> HWND {
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.is_null() {
        return foreground;
    }
    let root = unsafe { GetAncestor(foreground, GA_ROOT) };
    if root.is_null() {
        foreground
    } else {
        root
    }
}

fn fullscreen_or_maximized(window: HWND, rect: &RECT) -> bool {
    if unsafe { IsZoomed(window) } != 0 {
        return true;
    }

    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    (unsafe { GetMonitorInfoW(monitor, &mut info) }) != 0
        && rect.left <= info.rcMonitor.left
        && rect.top <= info.rcMonitor.top
        && rect.right >= info.rcMonitor.right
        && rect.bottom >= info.rcMonitor.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_bounds_are_half_open() {
        let rect = RECT {
            left: 10,
            top: 20,
            right: 110,
            bottom: 220,
        };
        assert!(within(&rect, (10, 20)));
        assert!(within(&rect, (109, 219)));
        assert!(!within(&rect, (9, 20)));
        assert!(!within(&rect, (110, 20)));
        assert!(!within(&rect, (10, 220)));
    }
}
