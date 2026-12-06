#[cfg(unix)]
use std::time::{Duration, Instant};

use crate::input::InputHandler;

#[cfg(any(target_os = "linux", all(unix, test)))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[path = "window/linux.rs"]
mod linux;
#[cfg(windows)]
#[path = "window/windows.rs"]
pub mod windows;

type Point = (i32, i32);

#[cfg(any(target_os = "linux", windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NativeSample {
    position: Point,
    cursor: Option<Point>,
}

#[derive(Default)]
struct MotionHistory {
    window: Option<(bool, Point)>,
    cursor: Option<Point>,
}

impl MotionHistory {
    fn update(
        &mut self,
        window: Option<(bool, Point)>,
        cursor: Option<Point>,
        terminal_delta: Option<(f32, f32)>,
    ) -> (f32, f32) {
        let window_delta = match (self.window, window) {
            (Some((previous_native, previous)), Some((native, current)))
                if previous_native == native =>
            {
                delta(previous, current)
            }
            _ => (0.0, 0.0),
        };
        let cursor_delta = self
            .cursor
            .zip(cursor)
            .map(|(previous, current)| delta(previous, current));
        self.window = window;
        self.cursor = cursor;

        if cursor.is_some() {
            cursor_delta.unwrap_or((0.0, 0.0))
        } else {
            terminal_delta.unwrap_or(window_delta)
        }
    }
}

fn delta(previous: Point, current: Point) -> (f32, f32) {
    (
        current.0.saturating_sub(previous.0) as f32,
        current.1.saturating_sub(previous.1) as f32,
    )
}

pub struct WindowMotion {
    history: MotionHistory,
    #[cfg(target_os = "linux")]
    backend: Option<linux::Worker>,
    #[cfg(windows)]
    backend: windows::Backend,
    #[cfg(unix)]
    reports: TerminalReports,
}

impl WindowMotion {
    pub fn new() -> Self {
        Self {
            history: MotionHistory::default(),
            #[cfg(target_os = "linux")]
            backend: linux::Worker::start(),
            #[cfg(windows)]
            backend: windows::Backend::new(),
            #[cfg(unix)]
            reports: TerminalReports::default(),
        }
    }

    pub fn reset_tracking(&mut self) {
        self.history = MotionHistory::default();
        #[cfg(unix)]
        {
            self.reports = TerminalReports::default();
        }
    }

    pub fn update(&mut self, input: &mut InputHandler) -> ((f32, f32), Option<bool>) {
        let terminal_delta = std::mem::take(&mut input.pointer_delta);
        let terminal_shaking = input.left_down || input.right_down || terminal_delta != (0.0, 0.0);

        #[cfg(target_os = "linux")]
        let (native, cursor) = self
            .backend
            .as_mut()
            .and_then(|backend| backend.sample(input))
            .map_or((None, None), |sample| {
                let cursor = if terminal_shaking {
                    sample.cursor
                } else {
                    None
                };
                (Some(sample.position), cursor)
            });
        #[cfg(windows)]
        let (native, cursor) = self.backend.sample().map_or((None, None), |sample| {
            (Some(sample.position), sample.cursor)
        });
        #[cfg(not(any(target_os = "linux", windows)))]
        let (native, cursor): (Option<Point>, Option<Point>) = (None, None);

        #[cfg(windows)]
        let focus = self.backend.take_focus_change();
        #[cfg(unix)]
        let focus = None;
        if focus.is_some() {
            self.history = MotionHistory::default();
        }

        #[cfg(unix)]
        let terminal = self
            .reports
            .update(input.window_position.take(), native.is_some());
        #[cfg(windows)]
        let terminal = None;

        let use_terminal_pointer = terminal_shaking && (cfg!(unix) || native.is_none());
        let motion = self.history.update(
            native
                .map(|point| (true, point))
                .or_else(|| terminal.map(|point| (false, point))),
            cursor,
            use_terminal_pointer.then_some(terminal_delta),
        );
        (motion, focus)
    }

    pub fn take_position_query(&mut self) -> bool {
        #[cfg(unix)]
        return self.reports.take_query();
        #[cfg(windows)]
        false
    }
}

#[cfg(unix)]
#[derive(Default)]
struct TerminalReports {
    last_position: Option<(Point, Instant)>,
    next_query: Option<Instant>,
    native: bool,
}

#[cfg(unix)]
impl TerminalReports {
    fn update(&mut self, report: Option<Point>, native: bool) -> Option<Point> {
        let now = Instant::now();
        self.native = native;
        if let Some(position) = report {
            self.last_position = Some((position, now));
        }
        if self
            .last_position
            .is_some_and(|(_, at)| now.duration_since(at) >= Duration::from_secs(1))
        {
            self.last_position = None;
        }
        self.last_position.map(|(position, _)| position)
    }

    fn take_query(&mut self) -> bool {
        let now = Instant::now();
        if self.native || self.next_query.is_some_and(|next| now < next) {
            return false;
        }

        let interval = if self.last_position.is_some() {
            60
        } else {
            350
        };
        self.next_query = Some(now + Duration::from_millis(interval));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn native_windows_do_not_poll_the_terminal_for_position() {
        let mut reports = TerminalReports::default();
        reports.update(None, true);
        assert!(!reports.take_query());
    }

    #[cfg(unix)]
    #[test]
    fn terminal_position_queries_are_throttled() {
        let mut reports = TerminalReports::default();
        assert!(reports.take_query());
        assert!(!reports.take_query());
    }

    #[test]
    fn rebaselines_when_the_motion_source_changes() {
        let mut history = MotionHistory::default();
        assert_eq!(
            history.update(Some((false, (200, 200))), None, None),
            (0.0, 0.0)
        );
        assert_eq!(
            history.update(Some((false, (204, 198))), None, None),
            (4.0, -2.0)
        );
        assert_eq!(
            history.update(Some((true, (40, 50))), None, None),
            (0.0, 0.0)
        );
        assert_eq!(
            history.update(Some((true, (44, 50))), Some((5, 6)), None),
            (0.0, 0.0)
        );
        assert_eq!(
            history.update(Some((true, (49, 50))), Some((5, 8)), None),
            (0.0, 2.0)
        );
        assert_eq!(
            history.update(Some((true, (50, 50))), None, None),
            (1.0, 0.0)
        );
        assert_eq!(
            history.update(Some((true, (55, 50))), None, Some((1.0, 2.0))),
            (1.0, 2.0)
        );
    }
}
