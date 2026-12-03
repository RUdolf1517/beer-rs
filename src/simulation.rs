// simulation.rs — Main simulation logic

use crate::types::*;
use crate::physics::FluidState;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use crate::input::Command;

const OCEAN_TOP: usize = 1;

pub struct Simulation {
    pub level: f32,
    target: f32,
    pub pouring: bool,
    pub frame: u32,
    vert_off: f32,
    vert_vel: f32,
    pub drink_idx: usize,
    pub is_empty: bool,
    pub fluid: FluidState,
    ax_lag: f32,
    ay_lag: f32,
    ax_s1: f32,
    ay_s1: f32,
    filt_vx: f32,
    filt_vy: f32,
    prev_cols: usize,
    key_ax: f32,
    key_ay: f32,
    rng: rand::rngs::StdRng,
}

impl Simulation {
    pub fn new() -> Self {
        let mut sim = Self {
            level: 0.72,
            target: 0.72,
            pouring: false,
            frame: 0,
            vert_off: 0.0,
            vert_vel: 0.0,
            drink_idx: 2,
            is_empty: false,
            fluid: FluidState::new(),
            ax_lag: 0.0,
            ay_lag: 0.0,
            ax_s1: 0.0,
            ay_s1: 0.0,
            filt_vx: 0.0,
            filt_vy: 0.0,
            prev_cols: 0,
            key_ax: 0.0,
            key_ay: 0.0,
            rng: StdRng::from_entropy(),
        };
        sim.fluid.reset(DRINKS[sim.drink_idx].foam_init);
        sim
    }

    pub fn apply(&mut self, command: Command, cols: usize) {
        match command {
            Command::Quit => {}
            Command::Drink if self.target > 0.0 => {
                self.target = (self.target - 0.05).max(0.0);
                self.fluid.fluid_h[cols / 2] -= 0.4;
                for foam in &mut self.fluid.foam_col[..cols] {
                    *foam = (*foam - 0.05).max(0.0);
                }
            }
            Command::Drink => {}
            Command::Refill => {
                self.target = 0.74;
                self.pouring = true;
            }
            Command::Select(index) => self.switch_drink(index, cols),
            Command::Next => self.switch_drink((self.drink_idx + 1) % DRINKS.len(), cols),
            Command::Push(x, y) => {
                self.key_ax += x as f32;
                self.key_ay += y as f32;
            }
        }
    }

    fn switch_drink(&mut self, index: usize, cols: usize) {
        self.drink_idx = index;
        if self.level > 0.02 {
            let drink = &DRINKS[index];
            for foam in &mut self.fluid.foam_col[..cols] {
                *foam = (*foam * 0.4 + drink.foam_init * 0.6).clamp(0.0, drink.foam_max);
            }
        }
    }

    pub fn drive(&mut self, dt: f32, motion: (f32, f32)) {
        let scale = (dt * 60.0).max(0.15);
        let velocity_alpha = 1.0 - (-dt * 45.0).exp();
        let delta_vx = velocity_alpha * (motion.0 / scale - self.filt_vx);
        let delta_vy = velocity_alpha * (motion.1 / scale - self.filt_vy);
        self.filt_vx += delta_vx;
        self.filt_vy += delta_vy;

        let raw_ax = (delta_vx / scale + self.key_ax).clamp(-45.0, 45.0);
        let raw_ay = (delta_vy / scale + self.key_ay).clamp(-45.0, 45.0);
        let key_decay = (-dt * 12.0).exp();
        self.key_ax *= key_decay;
        self.key_ay *= key_decay;

        let lag_alpha = 1.0 - (-dt * 42.0).exp();
        self.ax_s1 += lag_alpha * (raw_ax - self.ax_s1);
        self.ay_s1 += lag_alpha * (raw_ay - self.ay_s1);
        self.ax_lag += lag_alpha * (self.ax_s1 - self.ax_lag);
        self.ay_lag += lag_alpha * (self.ay_s1 - self.ay_lag);
    }

    pub fn step(&mut self, dt: f32, cols: usize, rows: usize) {
        self.frame = self.frame.wrapping_add(1);
        let dr = &DRINKS[self.drink_idx];
        let step_scale = dt * 60.0;
        let n = cols.min(MAX_COLS);
        let inner_bot = rows as f32;
        let inner_h = (rows - OCEAN_TOP) as f32;

        if self.prev_cols > 0 && n > self.prev_cols {
            self.fluid.fluid_h[self.prev_cols..n].fill(0.0);
            self.fluid.fluid_u[self.prev_cols..=n].fill(0.0);
            let edge_foam = self.fluid.foam_col[self.prev_cols - 1];
            self.fluid.foam_col[self.prev_cols..n].fill(edge_foam);
        }
        self.prev_cols = n;

        // Update level
        if self.level < self.target {
            self.level += 0.003 * step_scale;
            if self.pouring {
                self.fluid.fluid_h[n / 2] -= 0.08 * step_scale;
                self.fluid.foam_col[n / 2] += dr.foam_agitate * 8.0 * step_scale;
                if self.rng.gen_range(0..100) < 40 {
                    let sx = (n as f32 / 2.0) + (self.rng.gen_range(0.0..100.0) / 50.0 - 1.0) * 1.5;
                    let sy = inner_bot - self.level * inner_h;
                    let svx = (self.rng.gen_range(0.0..100.0) / 50.0 - 1.0) * 0.9;
                    let svy = -0.55 - (self.rng.gen_range(0.0..100.0) / 100.0) * 0.65;
                    self.fluid.spawn_drop(sx, sy, svx, svy, self.rng.gen_bool(0.5));
                }
            }
            if self.level >= self.target {
                self.level = self.target;
                self.pouring = false;
            }
        } else if self.level == self.target {
            self.pouring = false;
        } else {
            self.level -= 0.0025 * step_scale;
            if self.level < self.target {
                self.level = self.target;
            }
            self.pouring = false;
        }

        self.is_empty = self.level <= 0.002 && !self.pouring;
        if self.is_empty {
            self.level = 0.0;
            self.vert_off = 0.0;
            self.vert_vel = 0.0;
            self.fluid.reset(0.0);
            self.fluid.surf[..n].fill(inner_bot);
            self.fluid.ftop[..n].fill(inner_bot);
            return;
        }

        let eff_ax = self.ax_lag * dr.accel_gain;
        let eff_ay = self.ay_lag * dr.accel_gain;
        let g_eff = (dr.g_base - eff_ay * 0.045).clamp(0.10 * dr.g_base, 3.2 * dr.g_base);
        self.simulate_fluid(step_scale, n, dr, (inner_bot, inner_h), (eff_ax, eff_ay), g_eff);
        self.compute_surface(n, inner_bot, inner_h);
        self.spawn_bubbles(n, dr, inner_bot, eff_ax.abs() + eff_ay.abs());
        self.update_bubbles(step_scale, n, inner_bot, dr, g_eff / dr.g_base);
        self.update_drops(step_scale, n);
    }

    fn simulate_fluid(&mut self, step_scale: f32, n: usize, dr: &Drink,
                      (inner_bot, inner_h): (f32, f32), (eff_ax, eff_ay): (f32, f32), g_eff: f32) {
        let agitation = (eff_ax.abs() + eff_ay.abs()) * dr.foam_agitate * step_scale;
        let eff_depth = (self.level * inner_h * 0.45).clamp(0.8, 14.0);

        let substeps = (step_scale * 10.0).ceil() as usize;
        let substeps = substeps.max(8).min(32);
        let dt_sub = step_scale / substeps as f32;

        for _ in 0..substeps {
            let prev_vert_vel = self.vert_vel;
            let k_vert = if self.vert_off > 0.0 { 0.35 } else { 0.14 };
            self.vert_vel += (-k_vert * self.vert_off - 0.14 * self.vert_vel - eff_ay * 0.045) * dt_sub;
            self.vert_off += self.vert_vel * dt_sub;
            self.vert_off = self.vert_off.clamp(-2.5, 1.0);

            let rebound = if prev_vert_vel < -0.15 && self.vert_vel >= -0.15 {
                prev_vert_vel.abs() * 0.4
            } else {
                0.0
            };

            self.fluid.fluid_u[0] = 0.0;
            self.fluid.fluid_u[n] = 0.0;
            let ax_force = -eff_ax * 0.032;

            for i in 1..n {
                let visc = dr.visc * (self.fluid.fluid_u[i - 1] - 2.0 * self.fluid.fluid_u[i] + self.fluid.fluid_u[i + 1]);
                self.fluid.fluid_u[i] += dt_sub * (-g_eff * (self.fluid.fluid_h[i] - self.fluid.fluid_h[i - 1]) + ax_force - dr.drag * self.fluid.fluid_u[i] + visc);
                self.fluid.fluid_u[i] = self.fluid.fluid_u[i].clamp(-3.8, 3.8);
            }

            let ay_shear = eff_ay * 0.024 + rebound;
            let asym = 0.12 * (self.frame as f32 * 0.23).sin();

            for i in 0..n {
                let xnorm = ((i as f32 + 0.5) / n as f32) - 0.5;
                let profile = (1.0 - 12.0 * xnorm * xnorm) + asym * xnorm;
                let dh = -dt_sub * eff_depth * (self.fluid.fluid_u[i + 1] - self.fluid.fluid_u[i]) + dt_sub * ay_shear * profile;
                self.fluid.fluid_h[i] += dh;

                if self.level > 0.05 {
                    let rate = dh.abs() / dt_sub.max(0.01);
                    let near_wall = i <= 2 || i >= n - 3;
                    let thresh = if near_wall { dr.drop_thresh * 0.6 } else { dr.drop_thresh };
                    let chance = if near_wall { dr.drop_chance } else { dr.drop_chance / 2 };
                    if (rate > thresh || rebound > 0.08) && self.rng.gen_range(0..100) < chance as u32 {
                        let sy = inner_bot - self.level * inner_h + self.vert_off - self.fluid.fluid_h[i];
                        let svx = self.fluid.fluid_u[i] * 0.22 + (self.rng.gen_range(0.0..100.0) / 50.0 - 1.0) * 0.55;
                        let svx = if i <= 2 {
                            svx.abs() + 0.2
                        } else if i >= n - 3 {
                            -svx.abs() - 0.2
                        } else {
                            svx
                        };
                        let svy = -0.45 - (rate * 0.9 + rebound * 1.5).clamp(0.1, 1.4);
                        let sx = i as f32 + 0.5;
                        self.fluid.spawn_drop(sx, sy, svx, svy, self.rng.gen_bool(1.0 / 3.0));
                    }
                }
            }
        }

        // Clamp height
        let mut mean_h = 0.0;
        for i in 0..n { mean_h += self.fluid.fluid_h[i]; }
        mean_h /= n as f32;
        let h_lim = inner_h * 0.55;
        for i in 0..n {
            self.fluid.fluid_h[i] = (self.fluid.fluid_h[i] - mean_h).clamp(-h_lim, h_lim);
        }

        // Foam advection
        for i in 1..n {
            let flux = self.fluid.fluid_u[i] * step_scale * dr.foam_advect
                * if self.fluid.fluid_u[i] > 0.0 { self.fluid.foam_col[i - 1] } else { self.fluid.foam_col[i] };
            let max_f = 0.40 * if self.fluid.fluid_u[i] > 0.0 { self.fluid.foam_col[i - 1] } else { self.fluid.foam_col[i] };
            let flux = flux.clamp(-max_f, max_f);
            self.fluid.foam_col[i - 1] -= flux;
            self.fluid.foam_col[i] += flux;
        }

        // Foam diffusion
        for i in 1..n {
            let diff = 0.04 * step_scale * (self.fluid.foam_col[i - 1] - self.fluid.foam_col[i]);
            self.fluid.foam_col[i - 1] -= diff;
            self.fluid.foam_col[i] += diff;
        }

        // Foam limits
        let fcap = (dr.foam_max).min(0.26 * inner_h);
        for i in 0..n {
            self.fluid.foam_col[i] += agitation * (0.6 + 0.8 * (self.rng.gen_range(0.0..100.0) / 100.0));
            if self.fluid.foam_col[i] > dr.foam_base {
                self.fluid.foam_col[i] -= dr.foam_decay * step_scale;
            }
            self.fluid.foam_col[i] = self.fluid.foam_col[i].clamp(0.0, fcap);
        }
    }

    fn compute_surface(&mut self, n: usize, inner_bot: f32, inner_h: f32) {
        let base = inner_bot - self.level * inner_h;
        for i in 0..n {
            let l = self.fluid.fluid_h[if i > 0 { i - 1 } else { i }];
            let r = self.fluid.fluid_h[if i < n - 1 { i + 1 } else { i }];
            let sm = (l + self.fluid.fluid_h[i] * 2.0 + r) * 0.25;
            self.fluid.surf[i] = base + self.vert_off - sm;
            if self.fluid.surf[i] > inner_bot {
                self.fluid.surf[i] = inner_bot;
            }
            let foam_th = self.fluid.foam_col[i];
            self.fluid.ftop[i] = self.fluid.surf[i]
                - foam_th * (0.9 + 0.15 * (i as f32 * 0.7 + self.frame as f32 * 0.04).sin());
        }
    }

    fn spawn_bubbles(&mut self, n: usize, dr: &Drink, inner_bot: f32, acceleration: f32) {
        if self.level <= 0.05 { return; }
        let spawn_chance = (dr.bubble_rate as f32
            + (acceleration * 3.5).min(65.0)) as u32;
        for _k in 0..3 {
            if self.rng.gen_range(0u32..100) >= spawn_chance { continue; }
            for b in self.fluid.bubbles.iter_mut() {
                if b.active { continue; }
                b.active = true;
                b.x = SITE_FRAC[self.rng.gen_range(0..N_SITES) as usize] * n as f32;
                b.y = inner_bot - 0.3;
                b.vy = (0.04 + self.rng.gen_range(0.0..45.0) / 1000.0) * dr.bubble_speed;
                b.phase = self.rng.gen_range(0.0..62.8);
                break;
            }
        }
    }

    fn update_bubbles(&mut self, step_scale: f32, n: usize, inner_bot: f32, dr: &Drink, g_ratio: f32) {
        for row in &mut self.fluid.bubmap[..inner_bot as usize] {
            row[..n].fill("");
        }

        for b in self.fluid.bubbles.iter_mut() {
            if !b.active { continue; }
            let ci = b.x as usize;
            let ci = if ci >= n { n - 1 } else { ci };
            let u_loc = 0.5 * (self.fluid.fluid_u[ci] + self.fluid.fluid_u[ci + 1]);
            b.x += u_loc * 0.12 * step_scale;
            b.x = b.x.clamp(0.5, n as f32 - 0.5);
            b.y -= b.vy * g_ratio.clamp(0.25, 2.2) * step_scale;
            b.vy = (b.vy * (1.0 + 0.012 * step_scale)).min(0.50 * dr.bubble_speed);
            b.phase += 0.15 * step_scale;

            if b.y < self.fluid.surf[ci] + 0.3 {
                b.active = false;
                self.fluid.foam_col[ci] += 0.012;
                continue;
            }

            let bx = (b.x + b.phase.sin() * 0.35) as i32;
            let by = b.y as i32;
            if bx >= 0 && bx < n as i32 && by >= OCEAN_TOP as i32 && by < inner_bot as i32 {
                self.fluid.bubmap[by as usize][bx as usize] = if b.vy < if dr.fine_bubbles { 0.15 } else { 0.14 } {
                    "·"
                } else if dr.fine_bubbles || b.vy < 0.30 {
                    "°"
                } else {
                    "o"
                };
            }
        }
    }

    fn update_drops(&mut self, step_scale: f32, n: usize) {
        let ocean_top = 1;
        for d in self.fluid.drops.iter_mut() {
            if !d.active { continue; }
            d.vy += 0.068 * step_scale;
            d.x += d.vx * step_scale;
            d.y += d.vy * step_scale;
            if d.x <= 0.0 {
                d.x = 0.0;
                d.vx = d.vx.abs() * 0.55;
            } else if d.x >= n as f32 - 0.1 {
                d.x = n as f32 - 0.1;
                d.vx = -d.vx.abs() * 0.55;
            }
            let ci = d.x as usize;
            let ci = if ci >= n { n - 1 } else { ci };
            if d.y >= self.fluid.surf[ci] {
                d.active = false;
                self.fluid.fluid_h[ci] -= 0.06;
                self.fluid.foam_col[ci] += 0.03;
            } else if d.y < ocean_top as f32 {
                d.y = ocean_top as f32;
                d.vy = d.vy.abs() * 0.35;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_drink_controls_apply_in_order() {
        let mut sim = Simulation::new();
        assert_eq!(sim.drink_idx, 2);
        assert_eq!(sim.fluid.foam_col[0], DRINK_CZECH.foam_init);
        assert!(!sim.pouring);
        for command in [Command::Select(3), Command::Next, Command::Drink, Command::Drink] {
            sim.apply(command, 80);
        }
        assert_eq!(sim.drink_idx, 0);
        assert!((sim.target - 0.62).abs() < 0.001);
        assert_eq!(sim.fluid.fluid_h[40], -0.8);
        sim.apply(Command::Refill, 80);
        assert_eq!(sim.target, 0.74);
        assert!(sim.pouring);
    }

    #[test]
    fn horizontal_and_vertical_pushes_move_the_liquid() {
        let mut horizontal = Simulation::new();
        let mut vertical = Simulation::new();
        horizontal.apply(Command::Push(14, 0), 80);
        vertical.apply(Command::Push(0, -14), 80);
        for sim in [&mut horizontal, &mut vertical] {
            sim.drive(1.0 / 60.0, (0.0, 0.0));
            sim.step(1.0 / 60.0, 80, 24);
        }
        assert!(horizontal.fluid.fluid_h[0] > horizontal.fluid.fluid_h[79]);
        assert_eq!(horizontal.vert_off, 0.0);
        assert!(vertical.vert_off > 0.0);
    }
}
