mod frame_output;
mod graphics;
mod input;
mod physics;
mod renderer;
mod simulation;
mod types;
mod window;

use std::io::{self, IsTerminal, Write};
use std::time::{Duration, Instant};

use crossterm::{cursor, execute, terminal};
use frame_output::FrameWriter;
use input::{Command, InputHandler};
use renderer::Renderer;
use simulation::Simulation;
use types::{MAX_COLS, MAX_ROWS};

const STEP: Duration = Duration::from_nanos(16_666_667);
const MAX_CATCH_UP: u128 = 4;
#[cfg(unix)]
const TERMINAL_RESET: &[u8] = b"\x1b[?1004l\x1b[?1006l\x1b[?1002l\x1b[0m\x1b[?25h\x1b[?1049l";
#[cfg(windows)]
const TERMINAL_RESET: &[u8] = b"\x1b[0m\x1b[?25h\x1b[?1049l";

struct FrameClock {
    next: Instant,
}

impl FrameClock {
    fn wait(&self) -> Duration {
        let remaining = self.next.saturating_duration_since(Instant::now());
        Duration::from_millis(remaining.as_nanos().div_ceil(1_000_000) as u64)
    }

    fn steps(&mut self, now: Instant) -> usize {
        let Some(late) = now.checked_duration_since(self.next) else {
            return 0;
        };
        let period = STEP.as_nanos();
        let until_next = STEP - Duration::from_nanos((late.as_nanos() % period) as u64);
        // Keep the new deadline distinct from now even on coarse Instant clocks.
        self.next = now + until_next.max(Duration::from_micros(1));
        (1 + late.as_nanos() / period).min(MAX_CATCH_UP) as usize
    }
}

struct TerminalSession {
    output: Option<FrameWriter>,
    #[cfg(windows)]
    _output_mode: window::windows::OutputMode,
}

impl TerminalSession {
    fn enter() -> io::Result<Self> {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(io::Error::other("beer requires a terminal"));
        }
        #[cfg(windows)]
        let output_mode = window::windows::OutputMode::enable()?;
        terminal::enable_raw_mode()?;
        let mut session = Self {
            output: None,
            #[cfg(windows)]
            _output_mode: output_mode,
        };
        execute!(io::stdout(), terminal::EnterAlternateScreen, cursor::Hide)?;
        #[cfg(unix)]
        {
            let mut output = io::stdout().lock();
            output.write_all(b"\x1b[?1002h\x1b[?1006h\x1b[?1004h")?;
            output.flush()?;
        }
        #[cfg(windows)]
        execute!(io::stdout(), crossterm::event::EnableMouseCapture)?;
        session.output = Some(FrameWriter::new(TERMINAL_RESET)?);
        Ok(session)
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use crossterm::Command as _;
            let _ = crossterm::event::DisableMouseCapture.execute_winapi();
        }
        let _ = terminal::disable_raw_mode();

        if let Some(output) = self.output.take() {
            drop(output);
        } else {
            let mut output = io::stdout().lock();
            let _ = output
                .write_all(TERMINAL_RESET)
                .and_then(|()| output.flush());
        }
    }
}

fn main() -> io::Result<()> {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--version" || arg == "-V")
    {
        println!("beer-rs {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    #[cfg(unix)]
    let stop = {
        use signal_hook::consts::{SIGINT, SIGTERM};
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        for signal in [SIGINT, SIGTERM] {
            signal_hook::flag::register(signal, stop.clone())?;
        }
        stop
    };

    let mut session = TerminalSession::enter()?;
    let output = session
        .output
        .as_mut()
        .expect("terminal session has a writer");
    let mut sim = Simulation::new();
    let mut renderer = Renderer::new();
    let mut input = InputHandler::default();
    let mut window = window::WindowMotion::new();

    let mut clock = FrameClock {
        next: Instant::now(),
    };
    let mut need_full = true;
    let mut stalled_since = None;
    let mut visible = true;
    let (mut cols, mut rows) = (80, 24);
    #[cfg(windows)]
    let initial_size = terminal::size().ok();

    loop {
        #[cfg(unix)]
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(());
        }
        input.poll(clock.wait())?;
        if input.commands.contains(&Command::Quit) {
            return Ok(());
        }

        let now = Instant::now();
        let steps = clock.steps(now);
        if steps == 0 {
            continue;
        }

        if let Some(focused) = input.focus.take() {
            window.reset_tracking();
            sim.reset_drive();
            need_full |= focused;
        }

        let output_ready = output.ready(&mut renderer)?;
        #[cfg(unix)]
        let size = terminal::size().ok();
        #[cfg(windows)]
        let size = output.size().or(initial_size);
        if let Some((width, height)) = size {
            let nc = usize::from(width).min(MAX_COLS - 1);
            let nr = usize::from(height).min(MAX_ROWS - 1);
            let usable = nc > 8 && nr > 5;
            if usable {
                need_full |= !visible || (nc, nr) != (cols, rows);
                (cols, rows) = (nc, nr);
            }
            visible = usable;
        }

        let ((dx, dy), window_focus) = window.update(&mut input);
        if let Some(focused) = window_focus {
            sim.reset_drive();
            need_full |= focused;
        }

        sim.resize(cols, rows);
        for command in input.commands.drain(..) {
            sim.apply(command, cols);
        }

        let motion = (dx / steps as f32, dy / steps as f32);
        for _ in 0..steps {
            sim.drive(STEP.as_secs_f32(), motion);
            sim.step(STEP.as_secs_f32(), cols, rows);
        }

        if !output_ready {
            stalled_since.get_or_insert(now);
            continue;
        }
        need_full |= stalled_since
            .take()
            .is_some_and(|start| now.duration_since(start) >= Duration::from_millis(100));
        if !visible {
            #[cfg(windows)]
            output.present(None, false)?;
            continue;
        }

        renderer.render(&sim, cols, rows);
        let frame = renderer.to_bytes(cols, rows, need_full);
        output.present(Some(frame), window.take_position_query())?;
        need_full = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_clock_keeps_its_schedule_and_bounds_catch_up() {
        let start = Instant::now();
        let mut clock = FrameClock { next: start };
        assert_eq!(clock.steps(start), 1);
        assert_eq!(clock.steps(start + STEP / 2), 0);
        assert_eq!(clock.steps(start + STEP * 3), 3);
        assert_eq!(
            clock.steps(start + Duration::from_secs(1)),
            MAX_CATCH_UP as usize
        );
        assert_eq!(clock.steps(start + Duration::from_secs(1)), 0);
    }
}
