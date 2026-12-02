// simulation.rs — Main simulation logic

#![allow(dead_code)]

use crate::types::*;
use crate::physics::FluidState;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

const OCEAN_TOP: usize = 1;

pub struct Simulation {
    pub level: f32,
    pub target: f32,
    pub pouring: bool,
    pub frame: u32,
    pub vert_off: f32,
    pub vert_vel: f32,
    pub drink_idx: usize,
    pub is_empty: bool,
    pub fluid: FluidState,
    pub ax_lag: f32,
    pub ay_lag: f32,
    pub ax_s1: f32,
    pub ay_s1: f32,
    pub filt_vx: f32,
    pub filt_vy: f32,
    pub prev_fvx: f32,
    pub prev_fvy: f32,
    pub key_ax: f32,
    pub key_ay: f32,
    pub rng: rand::rngs::StdRng,
}

impl Simulation {
    pub fn new() -> Self {
        let mut sim = Self {
            level: 0.72,
            target: 0.72,
            pouring: true,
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
            prev_fvx: 0.0,
            prev_fvy: 0.0,
            key_ax: 0.0,
            key_ay: 0.0,
            rng: StdRng::seed_from_u64(42),
        };
        // Add initial wave perturbation so the simulation isn't completely flat
        sim.add_initial_waves();
        sim
    }

    fn add_initial_waves(&mut self) {
        for i in 0..MAX_COLS {
            self.fluid.fluid_h[i] = (self.rng.gen::<f32>() - 0.5) * 0.1;
        }
    }

    pub fn drink(&mut self) {
        if self.level > 0.002 {
            self.target = (self.target - 0.05).max(0.0);
        }
    }

    pub fn refill(&mut self) {
        self.target = 0.74;
        self.pouring = true;
    }

    pub fn switch_drink(&mut self, idx: usize) {
        self.drink_idx = idx;
        if self.level > 0.02 {
            let dr = &DRINKS[idx];
            for i in 0..MAX_COLS {
                self.fluid.foam_col[i] = (self.fluid.foam_col[i] * 0.4 + dr.foam_init * 0.6).min(dr.foam_max);
            }
        }
    }

    pub fn next_drink(&mut self) {
        self.drink_idx = (self.drink_idx + 1) % 4;
        if self.level > 0.02 {
            let dr = &DRINKS[self.drink_idx];
            for i in 0..MAX_COLS {
                self.fluid.foam_col[i] = (self.fluid.foam_col[i] * 0.4 + dr.foam_init * 0.6).min(dr.foam_max);
            }
        }
    }

    pub fn step(&mut self, dt: f32, cols: usize, rows: usize) {
        self.frame += 1;
        let dr = &DRINKS[self.drink_idx];
        let step_scale = dt * 60.0;
        let n = cols.min(MAX_COLS);
        let inner_bot = rows as f32;
        let inner_h = (rows - OCEAN_TOP) as f32;

        // Update level
        if self.level < self.target {
            self.level += 0.003 * step_scale;
            if self.pouring {
                self.fluid.fluid_h[n / 2] -= 0.08 * step_scale;
                self.fluid.foam_col[n / 2] += dr.foam_agitate * 8.0 * step_scale;
                if self.rng.gen_range(0..100) < 40 {
                    let sx = (n as f32 / 2.0) + (self.rng.gen_range(0.0..100.0) / 50.0 - 1.0) * 1.5;
                    let sy = inner_bot - self.level * inner_bot;
                    let svx = (self.rng.gen_range(0.0..100.0) / 50.0 - 1.0) * 0.9;
                    let svy = -0.55 - (self.rng.gen_range(0.0..100.0) / 100.0) * 0.65;
                    self.fluid.spawn_drop(sx, sy, svx, svy, self.rng.gen_bool(0.5));
                }
            }
            if self.level >= self.target {
                self.level = self.target;
                self.pouring = false;
            }
        } else if self.level > self.target {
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
            return;
        }

        self.simulate_fluid(dt, step_scale, n, dr, inner_bot, inner_h);
        self.compute_surface(n, inner_bot, inner_h);
        self.spawn_bubbles(dt, step_scale, n, dr, inner_h);
        self.update_bubbles(dt, step_scale, n, inner_bot);
        self.update_drops(dt, step_scale, n, inner_bot);
    }

    fn simulate_fluid(&mut self, _dt: f32, step_scale: f32, n: usize, dr: &Drink,
                      inner_bot: f32, inner_h: f32) {
        let eff_ax = self.ax_lag * dr.accel_gain;
        let eff_ay = self.ay_lag * dr.accel_gain;
        let agitation = (eff_ax.abs() + eff_ay.abs()) * dr.foam_agitate * step_scale;
        let g_base = dr.g_base;
        let g_eff = (dr.g_base - eff_ay * 0.045).clamp(0.10 * g_base, 3.2 * g_base);
        let eff_depth = (14.0_f32.min(self.level * inner_h * 0.45)).max(0.8);

        // Continuous wave agitation from horizontal movement
        let _wave_agitate = eff_ax.sin() * 0.002 * step_scale;

        let substeps = (step_scale * 10.0).ceil() as usize;
        let substeps = substeps.max(8).min(32);
        let dt_sub = step_scale / substeps as f32;

        let prev_vert_vel = self.vert_vel;
        for _s in 0..substeps {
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

        // Continuous wave agitation from horizontal acceleration
        // Drives waves even when the terminal is still
        let ambient_wave = 0.005 * step_scale;
        let wave_drive = eff_ax * 0.005 * step_scale + ambient_wave;
        for i in 0..n {
            let wave = (i as f32 * 0.3 + self.frame as f32 * 0.5).sin() * wave_drive;
            self.fluid.fluid_h[i] += wave;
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

    fn spawn_bubbles(&mut self, _dt: f32, _step_scale: f32, n: usize, dr: &Drink, inner_bot: f32) {
        if self.level <= 0.05 { return; }
        let spawn_chance = (dr.bubble_rate as f32
            + ((self.ax_lag.abs() + self.ay_lag.abs()) * 3.5).clamp(0.0, 65.0)) as u32;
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

    fn update_bubbles(&mut self, _dt: f32, step_scale: f32, n: usize, inner_bot: f32) {
        let g_base = DRINKS[self.drink_idx].g_base;
        let g_eff = DRINKS[self.drink_idx].g_base - self.ay_lag * 0.045;
        let g_ratio = g_eff / g_base;
        let ocean_top = 1;

        for b in self.fluid.bubbles.iter_mut() {
            if !b.active { continue; }
            let ci = b.x as usize;
            let ci = if ci >= n { n - 1 } else { ci };
            let u_loc = 0.5 * (self.fluid.fluid_u[ci] + self.fluid.fluid_u[ci + 1]);
            b.x += u_loc * 0.12 * step_scale;
            b.x = b.x.clamp(0.5, n as f32 - 0.5);
            b.y -= b.vy * g_ratio.clamp(0.25, 2.2) * step_scale;
            b.vy = (b.vy * (1.0 + 0.012 * step_scale)).min(0.50 * DRINKS[self.drink_idx].bubble_speed);
            b.phase += 0.15 * step_scale;

            if b.y < self.fluid.surf[ci] + 0.3 {
                b.active = false;
                self.fluid.foam_col[ci] += 0.012;
                continue;
            }

            let bx = (b.x + b.phase.sin() * 0.35) as i32;
            let by = b.y as i32;
            if bx >= 0 && bx < n as i32 && by >= ocean_top as i32 && by < inner_bot as i32 {
                self.fluid.bubmap[by as usize][bx as usize] = if b.vy < 0.15 { "\u{00b7}" } else { "\u{00b0}" };
            }
        }
    }

    fn update_drops(&mut self, _dt: f32, step_scale: f32, n: usize, _inner_bot: f32) {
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
