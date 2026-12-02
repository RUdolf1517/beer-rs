// main.rs — beer.rs entry point

mod types;
mod graphics;
mod physics;
mod simulation;
mod renderer;
mod input;

use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::{execute, queue};
use std::io::{self, Write};
use std::time::Duration;

use simulation::Simulation;
use renderer::Renderer;
use input::InputHandler;

fn main() -> io::Result<()> {
    let stdout = io::stdout();
    let mut out = stdout.lock();

    // Setup terminal
    enable_raw_mode()?;
    execute!(out, EnterAlternateScreen, EnableMouseCapture)?;

    // Print clear and hide cursor
    write!(out, "\033[?1049h\033[2J\033[?25l")?;
    out.flush()?;

    let mut sim = Simulation::new();
    let mut renderer = Renderer::new();
    let mut input = InputHandler::new();

    let mut last_time = std::time::Instant::now();
    let mut need_full = true;

    // Get initial terminal size
    let term_size = get_term_size();
    let (mut cols, mut rows) = term_size.unwrap_or((80, 24));

    loop {
        let now = std::time::Instant::now();
        let dt = (now - last_time).as_secs_f32();
        last_time = now;
        let dt = dt.max(0.002).min(0.05);

        // Poll input
        input.poll(Duration::from_millis(1));

        // Check terminal size
        if let Ok(new_size) = get_term_size() {
            let (nc, nr) = new_size;
            if nc != cols || nr != rows {
                cols = nc;
                rows = nr;
                need_full = true;
            }
        }

        let cols = (cols as usize).min(511);
        let rows = (rows as usize).min(199);

        if cols <= 8 || rows <= 4 {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }

        // Apply input to simulation
        let v_alpha = 1.0 - (-dt * 45.0).exp();
        sim.filt_vx += v_alpha * (input.mouse_dx / dt.max(0.15) - sim.filt_vx);
        sim.filt_vy += v_alpha * (input.mouse_dy / dt.max(0.15) - sim.filt_vy);

        let _raw_ax = (sim.filt_vx - sim.prev_fvx) / dt.max(0.15) + input.key_ax;
        let _raw_ay = (sim.filt_vy - sim.prev_fvy) / dt.max(0.15) + input.key_ay;
        sim.prev_fvx = sim.filt_vx;
        sim.prev_fvy = sim.filt_vy;
        input.key_ax *= (-dt * 12.0).exp();
        input.key_ay *= (-dt * 12.0).exp();

        // Process input commands
        if input.quit { break; }

        if let Some(cmd) = input.drink_cmd.take() {
            match cmd {
                0 => { sim.refill(); }
                1..=4 => { sim.switch_drink(cmd as usize - 1); }
                5 => { sim.next_drink(); }
                6 => { sim.drink(); }
                _ => {}
            }
        }

        // Step simulation
        sim.step(dt, cols, rows);

        // Render
        renderer.render(&sim, cols, rows);

        // Copy current grid to prev for next frame
        for y in 0..rows {
            for x in 0..cols {
                let idx = renderer.cell_at(x, y);
                renderer.prev_grid[idx] = renderer.grid[idx];
            }
        }

        // Output frame
        let frame = renderer.to_bytes(cols, rows, need_full);
        need_full = false;

        // Write raw bytes directly to fd (bypass crossterm stdout wrapper
        // which can mangle 0x1B escape bytes)
        let fd = libc::STDOUT_FILENO;
        let rc = unsafe {
            libc::write(fd, frame.as_ptr() as *const libc::c_void, frame.len())
        };
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }

        std::thread::sleep(Duration::from_millis(14));
    }

    // Cleanup
    write!(out, "\033[?1049l\033[?25h\033[0m\n")?;
    disable_raw_mode()?;
    execute!(out, LeaveAlternateScreen, DisableMouseCapture)?;

    Ok(())
}

fn get_term_size() -> Result<(u16, u16), io::Error> {
    crossterm::terminal::size()
}
