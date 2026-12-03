mod graphics;
mod input;
mod physics;
mod renderer;
mod simulation;
mod types;

use std::time::Duration;

use input::{Command, InputHandler};
use renderer::Renderer;
use simulation::Simulation;

use std::io::{self, IsTerminal, Write};

use crossterm::{cursor, execute, style, terminal};

struct TerminalSession;

impl TerminalSession {
    fn enter() -> io::Result<Self> {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(io::Error::other("beer requires a terminal"));
        }
        terminal::enable_raw_mode()?;
        let session = Self;
        execute!(io::stdout(), terminal::EnterAlternateScreen, cursor::Hide)?;
        #[cfg(unix)]
        {
            let mut output = io::stdout().lock();
            output.write_all(b"\x1b[?1002h\x1b[?1006h")?;
            output.flush()?;
        }
        #[cfg(windows)]
        execute!(io::stdout(), crossterm::event::EnableMouseCapture)?;
        Ok(session)
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            let _ = io::stdout().write_all(b"\x1b[?1006l\x1b[?1002l");
        }
        #[cfg(windows)]
        let _ = execute!(io::stdout(), crossterm::event::DisableMouseCapture);
        let _ = execute!(
            io::stdout(),
            style::ResetColor,
            cursor::Show,
            terminal::LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

fn main() -> io::Result<()> {
    let _terminal = TerminalSession::enter()?;
    let mut output = io::stdout().lock();
    let mut sim = Simulation::new();
    let mut renderer = Renderer::new();
    let mut input = InputHandler::default();

    let mut last_time = std::time::Instant::now();
    let mut need_full = true;

    let term_size = crossterm::terminal::size().unwrap_or((80, 24));
    let (mut cols, mut rows) = term_size;

    loop {
        let now = std::time::Instant::now();
        let dt = (now - last_time).as_secs_f32();
        last_time = now;
        let dt = dt.clamp(0.002, 0.05);

        input.poll(Duration::from_millis(1))?;

        if let Ok(new_size) = crossterm::terminal::size() {
            let (nc, nr) = new_size;
            if nc != cols || nr != rows {
                cols = nc;
                rows = nr;
                need_full = true;
            }
        }

        let cols = (cols as usize).min(511);
        let rows = (rows as usize).min(199);

        for command in input.commands.drain(..) {
            if command == Command::Quit {
                return Ok(());
            }
            sim.apply(command, cols);
        }

        let motion = std::mem::take(&mut input.pointer_delta);
        if cols <= 8 || rows <= 5 {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }

        sim.drive(dt, motion);
        sim.step(dt, cols, rows);
        renderer.render(&sim, cols, rows);

        let frame = renderer.to_bytes(cols, rows, need_full);
        output.write_all(frame)?;
        output.flush()?;
        renderer.frame_presented();
        need_full = false;

        std::thread::sleep(Duration::from_millis(14));
    }
}
