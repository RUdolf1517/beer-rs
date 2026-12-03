// renderer.rs — Renders simulation state to terminal cells

#![allow(dead_code)]

use crate::types::*;
use crate::graphics::Cell;
use crate::simulation::Simulation;

const OCEAN_TOP: usize = 1;
const BUFFER_SIZE: usize = 4 * 1024 * 1024;

pub struct Renderer {
    grid: Vec<Cell>,
    prev_grid: Vec<Cell>,
    buf: Vec<u8>,
}

impl Renderer {
    pub fn new() -> Self {
        let size = MAX_ROWS * MAX_COLS;
        let default = Cell::default_cell();
        Self {
            grid: vec![default; size],
            prev_grid: vec![default; size],
            buf: Vec::with_capacity(BUFFER_SIZE),
        }
    }

    #[inline]
    fn cell_at(&self, x: usize, y: usize) -> usize {
        y * MAX_COLS + x
    }

    #[inline]
    fn cell_at_mut(&mut self, x: usize, y: usize) -> usize {
        y * MAX_COLS + x
    }

    fn clampi(v: i32) -> i16 {
        if v < 0 { 0 } else if v > 255 { 255 } else { v as i16 }
    }

    fn rgb(r: i16, g: i16, b: i16) -> Color {
        Color::new(Self::clampi(r as i32), Self::clampi(g as i32), Self::clampi(b as i32))
    }

    fn set_cell(&mut self, x: usize, y: usize, fg: Color, bg: Color, glyph: &str, cols: usize) {
        if x >= cols || y >= MAX_ROWS { return; }
        let idx = self.cell_at_mut(x, y);
        let c = &mut self.grid[idx];
        c.fg = fg;
        c.bg = bg;
        let bytes = glyph.as_bytes();
        let n = bytes.len().min(4);
        c.glyph[..n].copy_from_slice(&bytes[..n]);
        c.glyph_len = n;
    }

    fn put_text(&mut self, x: usize, y: usize, fg: Color, bg: Color, s: &str, cols: usize) {
        let mut cx = x;
        for ch in s.chars() {
            if cx >= cols { return; }
            self.set_cell(cx, y, fg, bg, &ch.to_string(), cols);
            cx += 1;
        }
    }

    pub fn render(&mut self, sim: &Simulation, cols: usize, rows: usize) {
        let n = cols.min(MAX_COLS);
        let dr = &DRINKS[sim.drink_idx];
        let ocean_top = OCEAN_TOP;
        let inner_bot = rows as f32;
        let inner_h = (rows - ocean_top) as f32;

        // Clear grid
        for y in 0..rows {
            for x in 0..cols {
                let idx = self.cell_at_mut(x, y);
                self.grid[idx] = Cell::default_cell();
            }
        }

        // Header row
        let hdr_fg = Color::new(30, 30, 30);
        let hdr_bg = Color::new(235, 235, 235);
        for x in 0..cols {
            self.set_cell(x, 0, hdr_fg, hdr_bg, " ", cols);
        }
        self.put_text(1, 0, hdr_fg, hdr_bg,
            "[SPACE] Drink | [R] Refill | [1-4] Sort | [Q] Quit | [LMB] Shake | [RMB] Move", cols);

        // Status
        let pct = (sim.level * 100.0).round() as i32;
        let status = format!("{}: {:3}%", dr.name, pct);
        let slen = status.len();
        if cols > slen + 2 {
            self.put_text(cols - slen - 1, 0, hdr_fg, hdr_bg, &status, cols);
        }

        if !sim.is_empty {
            self.render_liquid(sim, n, dr, cols, rows, ocean_top, inner_h, inner_bot);
        }

        // Render drops
        for d in sim.fluid.drops.iter() {
            if !d.active { continue; }
            let dx = d.x as usize;
            let dy = d.y as usize;
            if dy >= ocean_top && dy < rows && dx < n {
                if (dy as f32) < sim.fluid.ftop[dx] {
                    let dc = if d.is_foam { dr.foam_drop_col } else { dr.drop_col };
                    let dg = if d.is_foam {
                        if d.vy.abs() > 0.35 { "\u{00b0}" } else { "\u{00b7}" }
                    } else {
                        if d.vy.abs() > 0.45 { "o" } else { "\u{2022}" }
                    };
                    self.set_cell(dx, dy, dc, Color::DEFAULT, dg, cols);
                }
            }
        }

        // Pouring stream
        if sim.pouring {
            let sx = n / 2;
            for k in 0..2 {
                let stop = sim.fluid.surf[(sx + k).min(n - 1)] as usize;
                for y in ocean_top..stop.min(rows) {
                    let dg = if (y + sim.frame as usize) & 1 != 0 { "\u{2591}" } else { " " };
                    self.set_cell(sx + k, y, dr.bubble_col, dr.beer_hi, dg, cols);
                }
            }
        }

        // Empty message
        if sim.is_empty {
            let msg_y = ocean_top + (inner_h as usize) / 2;
            self.put_text((n / 2).saturating_sub(5), msg_y,
                Color::new(255, 90, 90), Color::DEFAULT, "EMPTY! [R]", cols);
        }
    }

    fn render_liquid(&mut self, sim: &Simulation, n: usize, dr: &Drink,
                      cols: usize, rows: usize, ocean_top: usize, inner_h: f32, inner_bot: f32) {
        for i in 0..n {
            let foam_th = sim.fluid.surf[i] - sim.fluid.ftop[i];
            for y in ocean_top..rows {
                let y0 = y as f32;
                let y1 = y0 + 1.0;
                let f = self.ov(sim.fluid.ftop[i], sim.fluid.surf[i], y0, y1);
                let b = self.ov(sim.fluid.surf[i], inner_bot, y0, y1);
                let a = 1.0 - f - b;
                let a = if a < 0.0 { 0.0 } else { a };

                if a < 0.06 && f < 0.06 && b < 0.06 { continue; }

                let mut lc: [Option<Color>; 3] = [None, None, None];
                let mut lw: [f32; 3] = [0.0; 3];
                let mut lt: [u8; 3] = [0; 3];
                let mut ln = 0;

                if a > 0.06 {
                    lc[ln] = Some(Color::DEFAULT);
                    lt[ln] = 0;
                    lw[ln] = a;
                    ln += 1;
                }
                if f > 0.06 {
                    let fd = if foam_th > 0.1 {
                        ((y0 + 0.5 - sim.fluid.ftop[i]) / foam_th).clamp(0.0, 1.0)
                    } else { 0.0 };
                    lc[ln] = Some(dr.foam_hi.lerp(dr.foam_lo, fd));
                    lt[ln] = 1;
                    lw[ln] = f;
                    ln += 1;
                }
                if b > 0.06 {
                    let d = ((y0 + 0.5 - sim.fluid.surf[i]) / inner_h).clamp(0.0, 1.0);
                    lc[ln] = Some(dr.beer_hi.lerp(dr.beer_lo, d));
                    lt[ln] = 2;
                    lw[ln] = b;
                    ln += 1;
                }

                if ln == 0 { continue; }

                let top = lc[0].unwrap();
                let bot = lc[ln - 1].unwrap();
                let frac = lw[ln - 1];
                let lvl = if ln == 1 { 8 } else { (frac * 8.0 + 0.5) as usize };
                let lvl = lvl.min(8);

                if ln > 1 && lvl > 0 && lvl < 8 {
                    self.set_cell(i, y, bot, top, &CAVA_BLOCKS[lvl], cols);
                } else {
                    let use_bot = ln == 1 || lvl >= 8;
                    let solid = if use_bot { bot } else { top };
                    if solid.r < 0 { continue; }
                    let is_foam = if use_bot { lt[ln - 1] == 1 } else { lt[0] == 1 };
                    let mut gl = " ";
                    let mut fg = Color::DEFAULT;

                    if is_foam {
                        let hv = self.hash2(i as u32, y as u32, (sim.frame / 30) as u32) % 7;
                        if hv == 0 { gl = "\u{00b7}"; }
                        else if hv == 1 { gl = "\u{00b0}"; }
                        if gl != " " { fg = solid.shade(-20); }
                    } else {
                        let bubble = sim.fluid.bubmap[y][i];
                        if !bubble.is_empty() {
                            gl = bubble;
                            fg = dr.bubble_col;
                        }
                    }

                    self.set_cell(i, y, fg, solid, gl, cols);
                }
            }
        }
    }

    fn ov(&self, a: f32, b: f32, y0: f32, y1: f32) -> f32 {
        let lo = a.max(y0);
        let hi = b.min(y1);
        if hi > lo { hi - lo } else { 0.0 }
    }

    fn hash2(&self, x: u32, y: u32, t: u32) -> u32 {
        let h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263) ^ t.wrapping_mul(2246822519);
        let h = h.wrapping_mul(1274126177);
        h ^ (h >> 13)
    }

    pub fn to_bytes(&mut self, cols: usize, rows: usize, full_redraw: bool) -> &[u8] {
        self.buf.clear();
        if full_redraw {
            self.buf.extend_from_slice(b"\x1b[2J");
        }

        let mut lf = None;
        let mut lb = None;
        let mut cur_x: i32 = -1;
        let mut cur_y: i32 = -1;

        for y in 0..rows {
            for x in 0..cols {
                let idx = self.cell_at(x, y);
                let c = self.grid[idx];
                let p = self.prev_grid[idx];
                let same = c.fg == p.fg && c.bg == p.bg && c.glyph[..c.glyph_len] == p.glyph[..p.glyph_len];
                if !full_redraw && same { continue; }

                let is_space = c.glyph_len == 1 && c.glyph[0] == b' ';
                let need_fg = !is_space && Some(c.fg) != lf;
                let need_bg = Some(c.bg) != lb;

                if cur_y != y as i32 || cur_x != x as i32 || cur_x >= cols as i32 {
                    // \x1b[y;xH
                    self.buf.push(0x1b);
                    self.buf.push(b'[');
                    self.buf.extend_from_slice(itoa::Buffer::new().format(y + 1).as_bytes());
                    self.buf.push(b';');
                    self.buf.extend_from_slice(itoa::Buffer::new().format(x + 1).as_bytes());
                    self.buf.push(b'H');
                }

                if need_fg || need_bg {
                    if need_fg && need_bg {
                        self.buf.push(0x1b);
                        self.buf.push(b'[');
                        if c.fg.r < 0 {
                            self.buf.extend_from_slice(b"39");
                        } else {
                            self.buf.extend_from_slice(b"38;2;");
                            self.buf.extend_from_slice(itoa::Buffer::new().format(c.fg.r as i32).as_bytes());
                            self.buf.push(b';');
                            self.buf.extend_from_slice(itoa::Buffer::new().format(c.fg.g as i32).as_bytes());
                            self.buf.push(b';');
                            self.buf.extend_from_slice(itoa::Buffer::new().format(c.fg.b as i32).as_bytes());
                        }
                        self.buf.push(b';');
                        if c.bg.r < 0 {
                            self.buf.extend_from_slice(b"49");
                        } else {
                            self.buf.extend_from_slice(b"48;2;");
                            self.buf.extend_from_slice(itoa::Buffer::new().format(c.bg.r as i32).as_bytes());
                            self.buf.push(b';');
                            self.buf.extend_from_slice(itoa::Buffer::new().format(c.bg.g as i32).as_bytes());
                            self.buf.push(b';');
                            self.buf.extend_from_slice(itoa::Buffer::new().format(c.bg.b as i32).as_bytes());
                        }
                        self.buf.push(b'm');
                        lf = Some(c.fg);
                        lb = Some(c.bg);
                    } else if need_fg {
                        self.buf.push(0x1b);
                        self.buf.push(b'[');
                        if c.fg.r < 0 {
                            self.buf.extend_from_slice(b"39m");
                        } else {
                            self.buf.extend_from_slice(b"38;2;");
                            self.buf.extend_from_slice(itoa::Buffer::new().format(c.fg.r as i32).as_bytes());
                            self.buf.push(b';');
                            self.buf.extend_from_slice(itoa::Buffer::new().format(c.fg.g as i32).as_bytes());
                            self.buf.push(b';');
                            self.buf.extend_from_slice(itoa::Buffer::new().format(c.fg.b as i32).as_bytes());
                            self.buf.push(b'm');
                        }
                        lf = Some(c.fg);
                    } else {
                        self.buf.push(0x1b);
                        self.buf.push(b'[');
                        if c.bg.r < 0 {
                            self.buf.extend_from_slice(b"49m");
                        } else {
                            self.buf.extend_from_slice(b"48;2;");
                            self.buf.extend_from_slice(itoa::Buffer::new().format(c.bg.r as i32).as_bytes());
                            self.buf.push(b';');
                            self.buf.extend_from_slice(itoa::Buffer::new().format(c.bg.g as i32).as_bytes());
                            self.buf.push(b';');
                            self.buf.extend_from_slice(itoa::Buffer::new().format(c.bg.b as i32).as_bytes());
                            self.buf.push(b'm');
                        }
                        lb = Some(c.bg);
                    }
                }

                self.buf.extend_from_slice(&c.glyph[..c.glyph_len]);
                cur_x = x as i32 + 1;
                cur_y = y as i32;
            }
        }

        if !self.buf.is_empty() {
            self.buf.push(0x1b);
            self.buf.push(b'[');
            self.buf.extend_from_slice(b"0m");
        }

        &self.buf
    }

    pub fn frame_presented(&mut self) {
        std::mem::swap(&mut self.grid, &mut self.prev_grid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diffs_against_the_last_presented_frame() {
        let mut renderer = Renderer::new();
        let gray = Color::new(100, 100, 100);
        renderer.set_cell(0, 0, gray, gray, "A", 2);
        let full = renderer.to_bytes(2, 1, true);
        assert!(full.starts_with(b"\x1b[2J"));
        assert!(!full.contains(&0));
        assert!(!renderer.to_bytes(2, 1, false).is_empty());
        renderer.frame_presented();
        renderer.set_cell(0, 0, gray, gray, "A", 2);
        assert!(renderer.to_bytes(2, 1, false).is_empty());
        renderer.set_cell(0, 0, gray, gray, "B", 2);
        assert!(renderer.to_bytes(2, 1, false).contains(&b'B'));
        let full = renderer.to_bytes(2, 1, true);
        assert!(full.starts_with(b"\x1b[2J"));
        assert!(!full.contains(&0));
    }
}
