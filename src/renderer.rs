// renderer.rs — Renders simulation state to terminal cells

use crate::graphics::Cell;
use crate::simulation::Simulation;
use crate::types::*;

const OCEAN_TOP: usize = 1;
const BUFFER_SIZE: usize = 16 * 1024;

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

    fn set_cell(&mut self, x: usize, y: usize, fg: Color, bg: Color, glyph: &str, cols: usize) {
        if x >= cols || y >= MAX_ROWS {
            return;
        }
        let idx = self.cell_at(x, y);
        let c = &mut self.grid[idx];
        c.fg = fg;
        c.bg = bg;
        c.set_glyph(glyph);
    }

    fn put_text(&mut self, x: usize, y: usize, fg: Color, bg: Color, s: &str, cols: usize) {
        let mut utf8 = [0; 4];
        for (x, ch) in (x..cols).zip(s.chars()) {
            self.set_cell(x, y, fg, bg, ch.encode_utf8(&mut utf8), cols);
        }
    }

    pub fn render(&mut self, sim: &Simulation, cols: usize, rows: usize) {
        let n = cols.min(MAX_COLS);
        let dr = &DRINKS[sim.drink_idx];
        let ocean_top = OCEAN_TOP;
        let inner_h = (rows - ocean_top) as f32;

        for row in self.grid.chunks_exact_mut(MAX_COLS).take(rows) {
            row[..cols].fill(Cell::default_cell());
        }
        self.render_header(dr, sim.level, cols);

        if !sim.is_empty {
            self.render_liquid(sim, dr, cols, rows);
        }

        // Render drops
        for d in sim.fluid.drops.iter() {
            if !d.active {
                continue;
            }
            let dx = d.x as usize;
            let dy = d.y as usize;
            if dy >= ocean_top && dy < rows && dx < n {
                if (dy as f32) < sim.fluid.ftop[dx] {
                    let dc = if d.is_foam {
                        dr.foam_drop_col
                    } else {
                        dr.drop_col
                    };
                    let dg = if d.is_foam {
                        if d.vy.abs() > 0.35 {
                            "\u{00b0}"
                        } else {
                            "\u{00b7}"
                        }
                    } else {
                        if d.vy.abs() > 0.45 {
                            "o"
                        } else {
                            "\u{2022}"
                        }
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
                    let dg = if (y + sim.frame as usize) & 1 != 0 {
                        "\u{2591}"
                    } else {
                        " "
                    };
                    self.set_cell(sx + k, y, dr.bubble_col, dr.beer_hi, dg, cols);
                }
            }
        }

        // Empty message
        if sim.is_empty {
            let msg_y = ocean_top + (inner_h as usize) / 2;
            self.put_text(
                (n / 2).saturating_sub(5),
                msg_y,
                Color::new(255, 90, 90),
                Color::DEFAULT,
                "EMPTY! [R]",
                cols,
            );
        }
    }

    fn render_header(&mut self, drink: &Drink, level: f32, cols: usize) {
        let chrome = Color::new(22, 27, 31);
        let text = Color::new(216, 224, 225);
        let accent = Color::new(255, 242, 207);
        for x in 0..cols {
            self.set_cell(x, 0, text, chrome, " ", cols);
        }

        let pct = (level * 100.0).round() as u8;
        let status = format!("{}: {:3}%", drink.name, pct);
        let compact = format!("{pct}%");
        let (status, status_x) = if status.len() + 2 <= cols {
            (status.as_str(), cols - status.len() - 1)
        } else {
            (compact.as_str(), cols.saturating_sub(compact.len() + 1))
        };
        let mut x = 1;
        for label in [
            "[SPACE] Drink",
            "[R] Refill",
            "[1–4] Sort",
            "[Q] Quit",
            "[LMB] Shake",
            "[RMB] Move",
        ] {
            let width = label.chars().count();
            if x + width + 1 > status_x {
                break;
            }
            self.put_text(x, 0, text, chrome, label, cols);
            x += width + 2;
        }
        if status_x >= 2 {
            let swatch = drink.beer_hi.lerp(drink.foam_hi, 0.25);
            self.set_cell(status_x - 2, 0, swatch, chrome, "▌", cols);
        }
        self.put_text(status_x, 0, accent, chrome, status, cols);
    }

    fn render_liquid(&mut self, sim: &Simulation, drink: &Drink, cols: usize, rows: usize) {
        for x in 0..cols {
            let surface = sim.fluid.surf[x];
            let foam_top = sim.fluid.ftop[x];
            let foam_height = (surface - foam_top).max(0.1);
            let liquid_height = (rows as f32 - surface).max(1.0);
            let first_row = (foam_top as usize).max(OCEAN_TOP);

            // A broad reflection to the left makes the liquid read as a curved glass.
            let across = (x as f32 + 0.5) / cols as f32;
            let reflection = (1.0 - 2.8 * (across - 0.32).abs()).max(0.0);
            let edge_shadow = (2.0 * across - 1.0).abs();
            let glass_glint = (1.0 - 17.0 * (across - 0.20).abs()).max(0.0);
            let tangent =
                sim.fluid.surf[(x + 1).min(cols - 1)] - sim.fluid.surf[x.saturating_sub(1)];
            let rim_light = 12.0 + (-tangent * 4.0).clamp(-4.0, 9.0);

            for y in first_row..rows {
                let top = y as f32;
                let bottom = top + 1.0;
                let depth = ((top + 0.5 - surface) / liquid_height).clamp(0.0, 1.0);
                let body = drink
                    .beer_hi
                    .lerp(drink.beer_lo, depth * (1.35 - 0.35 * depth));
                let shine =
                    (17.0 * reflection * reflection + 7.0 * glass_glint) * (1.0 - 0.75 * depth);
                let rim = rim_light * (1.0 - 0.75 * (top - surface).abs()).max(0.0);
                let shadow = 10.0 * edge_shadow * edge_shadow;
                let beer = body.shade((shine + rim - shadow) as i16);

                if top >= surface {
                    self.liquid_cell(x, y, beer, drink, sim, cols);
                    continue;
                }

                let foam_amount = Self::coverage(foam_top, surface, top, bottom);
                let beer_amount = (bottom - surface).max(0.0);
                let air = 1.0 - foam_amount - beer_amount;
                let foam_depth = ((top + 0.5 - foam_top) / foam_height).clamp(0.0, 1.0);
                let foam = drink
                    .foam_hi
                    .lerp(drink.foam_lo, foam_depth)
                    .shade((5.0 * reflection - 5.0 * edge_shadow) as i16);

                if air > 0.06 && foam_amount > 0.06 && beer_amount > 0.06 {
                    let covered = foam_amount + beer_amount;
                    let level = (covered * 8.0).round() as usize;
                    let color = beer.lerp(foam, foam_amount / covered);
                    self.set_cell(x, y, color, Color::DEFAULT, CAVA_BLOCKS[level], cols);
                    continue;
                }

                let lower_is_beer = beer_amount > 0.06;
                let (lower, frac) = if lower_is_beer {
                    (beer, beer_amount)
                } else if foam_amount > 0.06 {
                    (foam, foam_amount)
                } else {
                    continue;
                };
                let upper = if air > 0.06 {
                    Color::DEFAULT
                } else if foam_amount > 0.06 {
                    foam
                } else {
                    beer
                };

                let level = (frac * 8.0).round() as usize;
                if upper != lower && (1..8).contains(&level) {
                    self.set_cell(x, y, lower, upper, CAVA_BLOCKS[level], cols);
                } else if lower_is_beer && (upper == lower || level == 8) {
                    self.liquid_cell(x, y, beer, drink, sim, cols);
                } else if upper != Color::DEFAULT || level == 8 {
                    let texture = Self::hash2(x as u32, y as u32, 0);
                    let grain = match texture % 13 {
                        0 | 1 => "·",
                        2 if foam_depth > 0.25 => "°",
                        _ => " ",
                    };
                    let foam = foam.shade((texture % 5) as i16 - 2);
                    self.set_cell(x, y, foam.shade(-27), foam, grain, cols);
                }
            }
        }
    }

    fn liquid_cell(
        &mut self,
        x: usize,
        y: usize,
        beer: Color,
        drink: &Drink,
        sim: &Simulation,
        cols: usize,
    ) {
        let bubble = sim.fluid.bubmap[y][x];
        let (ink, glyph) = if bubble.is_empty() {
            (Color::DEFAULT, " ")
        } else {
            let glint = match bubble {
                "o" => 0.40,
                "°" => 0.25,
                _ => 0.10,
            };
            (drink.bubble_col.lerp(drink.foam_hi, glint), bubble)
        };
        self.set_cell(x, y, ink, beer, glyph, cols);
    }

    fn coverage(a: f32, b: f32, y0: f32, y1: f32) -> f32 {
        let lo = a.max(y0);
        let hi = b.min(y1);
        if hi > lo {
            hi - lo
        } else {
            0.0
        }
    }

    fn hash2(x: u32, y: u32, t: u32) -> u32 {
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
                let glyph = c.glyph();
                let is_space = glyph == b" ";
                let same = (is_space || c.fg == p.fg) && c.bg == p.bg && glyph == p.glyph();
                if !full_redraw && same {
                    continue;
                }

                let need_fg = !is_space && Some(c.fg) != lf;
                let need_bg = Some(c.bg) != lb;

                if cur_y != y as i32 || cur_x != x as i32 || cur_x >= cols as i32 {
                    // \x1b[y;xH
                    self.buf.push(0x1b);
                    self.buf.push(b'[');
                    self.buf
                        .extend_from_slice(itoa::Buffer::new().format(y + 1).as_bytes());
                    self.buf.push(b';');
                    self.buf
                        .extend_from_slice(itoa::Buffer::new().format(x + 1).as_bytes());
                    self.buf.push(b'H');
                }

                if need_fg || need_bg {
                    self.buf.extend_from_slice(b"\x1b[");
                    if need_fg {
                        Self::push_color(&mut self.buf, c.fg, true);
                        lf = Some(c.fg);
                    }
                    if need_bg {
                        if need_fg {
                            self.buf.push(b';');
                        }
                        Self::push_color(&mut self.buf, c.bg, false);
                        lb = Some(c.bg);
                    }
                    self.buf.push(b'm');
                }

                self.buf.extend_from_slice(glyph);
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

    fn push_color(buffer: &mut Vec<u8>, color: Color, foreground: bool) {
        if color == Color::DEFAULT {
            buffer.extend_from_slice(if foreground { b"39" } else { b"49" });
        } else {
            buffer.extend_from_slice(if foreground { b"38;2" } else { b"48;2" });
            for channel in [color.r, color.g, color.b] {
                buffer.push(b';');
                buffer.extend_from_slice(itoa::Buffer::new().format(channel).as_bytes());
            }
        }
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
