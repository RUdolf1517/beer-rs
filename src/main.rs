mod graphics;
mod input;
mod physics;
mod renderer;
mod simulation;
mod types;
mod window;

use std::time::Duration;

use input::{Command, InputHandler};
use renderer::Renderer;
use simulation::Simulation;

#[cfg(unix)]
use std::io::Write;
use std::io::{self, IsTerminal};

use crossterm::{cursor, execute, style, terminal};

struct TerminalSession {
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
        let session = Self {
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
        Ok(session)
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            let _ = io::stdout().write_all(b"\x1b[?1004l\x1b[?1006l\x1b[?1002l");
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

    let _terminal = TerminalSession::enter()?;
    #[cfg(unix)]
    let mut output = io::stdout().lock();
    #[cfg(windows)]
    let mut output = window::windows::FrameWriter::new()?;
    let mut sim = Simulation::new();
    let mut renderer = Renderer::new();
    let mut input = InputHandler::default();
    let mut window = window::WindowMotion::new();

    let mut last_time = std::time::Instant::now();
    let mut need_full = true;

    let term_size = crossterm::terminal::size().unwrap_or((80, 24));
    let (mut cols, mut rows) = term_size;

    loop {
        #[cfg(unix)]
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(());
        }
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

        let motion = window.update(
            &mut input,
            #[cfg(unix)]
            &mut output,
        )?;
        if cols <= 8 || rows <= 5 {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }

        sim.drive(dt, motion);
        sim.step(dt, cols, rows);
        #[cfg(windows)]
        if !output.ready(&mut renderer)? {
            std::thread::sleep(Duration::from_millis(14));
            continue;
        }

        renderer.render(&sim, cols, rows);
        let frame = renderer.to_bytes(cols, rows, need_full);
        #[cfg(unix)]
        {
            output.write_all(frame)?;
            output.flush()?;
            renderer.frame_presented();
        }
        #[cfg(windows)]
        output.present(frame)?;
        need_full = false;

        std::thread::sleep(Duration::from_millis(14));
    }
}
