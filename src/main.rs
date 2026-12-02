// main.rs — beer.rs. Only libc::write for output, crossterm only for input/size.

mod types;
mod graphics;
mod physics;
mod simulation;
mod renderer;
mod input;

use std::time::Duration;

use simulation::Simulation;
use renderer::Renderer;
use input::InputHandler;

fn write_raw(data: &[u8]) {
    unsafe {
        libc::write(libc::STDOUT_FILENO, data.as_ptr() as *const libc::c_void, data.len());
    }
}

fn main() {
    // Setup: raw mode + alt screen via crossterm (only for terminal config, not output)
    crossterm::terminal::enable_raw_mode().ok();
    // Manually enter alt screen and clear via libc::write
    write_raw(b"\x1b[?1049h\x1b[2J\x1b[?25l\x1b[H");

    let mut sim = Simulation::new();
    let mut renderer = Renderer::new();
    let mut input = InputHandler::new();

    let mut last_time = std::time::Instant::now();
    let mut need_full = true;

    let term_size = crossterm::terminal::size().unwrap_or((80, 24));
    let (mut cols, mut rows) = term_size;

    loop {
        let now = std::time::Instant::now();
        let dt = (now - last_time).as_secs_f32();
        last_time = now;
        let dt = dt.max(0.002).min(0.05);

        input.poll(Duration::from_millis(1));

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

        if cols <= 8 || rows <= 4 {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }

        let v_alpha = 1.0 - (-dt * 45.0).exp();
        sim.filt_vx += v_alpha * (input.mouse_dx / dt.max(0.15) - sim.filt_vx);
        sim.filt_vy += v_alpha * (input.mouse_dy / dt.max(0.15) - sim.filt_vy);

        let _raw_ax = (sim.filt_vx - sim.prev_fvx) / dt.max(0.15) + input.key_ax;
        let _raw_ay = (sim.filt_vy - sim.prev_fvy) / dt.max(0.15) + input.key_ay;
        sim.prev_fvx = sim.filt_vx;
        sim.prev_fvy = sim.filt_vy;
        input.key_ax *= (-dt * 12.0).exp();
        input.key_ay *= (-dt * 12.0).exp();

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

        sim.step(dt, cols, rows);
        renderer.render(&sim, cols, rows);

        for y in 0..rows {
            for x in 0..cols {
                let idx = renderer.cell_at(x, y);
                renderer.prev_grid[idx] = renderer.grid[idx];
            }
        }

        let frame = renderer.to_bytes(cols, rows, need_full);
        need_full = false;
        write_raw(&frame);

        std::thread::sleep(Duration::from_millis(14));
    }

    // Cleanup
    write_raw(b"\x1b[?25h\x1b[0m\n\x1b[?1049l");
    crossterm::terminal::disable_raw_mode().ok();
}
