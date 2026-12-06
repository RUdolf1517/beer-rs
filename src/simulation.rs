// simulation.rs — Main simulation logic

use crate::input::Command;
use crate::physics::{BubbleKind, FluidState};
use crate::types::*;
use rand::rngs::SmallRng;
use rand::{Rng, SeedableRng};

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
    size: Option<(usize, usize)>,
    key_ax: f32,
    key_ay: f32,
    rng: SmallRng,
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
            size: None,
            key_ax: 0.0,
            key_ay: 0.0,
            rng: SmallRng::from_entropy(),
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
                self.key_ax = (self.key_ax + x as f32).clamp(-45.0, 45.0);
                self.key_ay = (self.key_ay + y as f32).clamp(-45.0, 45.0);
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

    pub fn reset_drive(&mut self) {
        self.filt_vx = 0.0;
        self.filt_vy = 0.0;
        self.key_ax = 0.0;
        self.key_ay = 0.0;
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let Some((old_cols, old_rows)) = self.size.replace((cols, rows)) else {
            return;
        };
        if (cols, rows) == (old_cols, old_rows) {
            return;
        }

        let x_scale = cols as f32 / old_cols as f32;
        let y_scale = (rows - OCEAN_TOP) as f32 / (old_rows - OCEAN_TOP) as f32;
        if cols != old_cols {
            let heights = self.fluid.fluid_h;
            let velocities = self.fluid.fluid_u;
            let foam = self.fluid.foam_col;
            for x in 0..cols {
                let center = (x as f32 + 0.5) / x_scale - 0.5;
                self.fluid.fluid_h[x] = interpolate(&heights[..old_cols], center);
                self.fluid.foam_col[x] = interpolate(&foam[..old_cols], center);
                self.fluid.fluid_u[x] = interpolate(&velocities[..=old_cols], x as f32 / x_scale);
            }
            self.fluid.fluid_u[cols] = 0.0;
        }
        for height in &mut self.fluid.fluid_h[..cols] {
            *height *= y_scale;
        }

        let scale_y = |y: f32| OCEAN_TOP as f32 + (y - OCEAN_TOP as f32) * y_scale;
        for bubble in self.fluid.bubbles.iter_mut().filter(|bubble| bubble.active) {
            bubble.x *= x_scale;
            bubble.y = scale_y(bubble.y);
        }
        for drop in self.fluid.drops.iter_mut().filter(|drop| drop.active) {
            drop.x *= x_scale;
            drop.y = scale_y(drop.y);
        }
    }

    pub fn drive(&mut self, dt: f32, motion: (f32, f32)) {
        let scale = (dt * 60.0).max(0.15);
        let velocity_alpha = 1.0 - (-dt * 45.0).exp();
        let target_vx = (motion.0 / scale).clamp(-64.0, 64.0);
        let target_vy = (motion.1 / scale).clamp(-64.0, 64.0);
        let delta_vx = velocity_alpha * (target_vx - self.filt_vx);
        let delta_vy = velocity_alpha * (target_vy - self.filt_vy);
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
                    self.fluid
                        .spawn_drop(sx, sy, svx, svy, self.rng.gen_bool(0.5));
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

        let empty = self.level <= 0.002 && !self.pouring;
        if empty {
            self.level = 0.0;
            self.vert_off = 0.0;
            self.vert_vel = 0.0;
            if !self.is_empty {
                self.fluid.reset(0.0);
            }
            self.is_empty = true;
            self.fluid.surf[..n].fill(inner_bot);
            self.fluid.ftop[..n].fill(inner_bot);
            return;
        }
        self.is_empty = false;

        let eff_ax = self.ax_lag * dr.accel_gain;
        let eff_ay = self.ay_lag * dr.accel_gain;
        let g_eff = (dr.g_base - eff_ay * 0.045).clamp(0.10 * dr.g_base, 3.2 * dr.g_base);
        self.simulate_fluid(
            step_scale,
            n,
            dr,
            (inner_bot, inner_h),
            (eff_ax, eff_ay),
            g_eff,
        );
        self.compute_surface(n, inner_bot, inner_h);
        self.spawn_bubbles(n, dr, inner_bot, eff_ax.abs() + eff_ay.abs());
        self.update_bubbles(step_scale, n, inner_bot, dr, g_eff / dr.g_base);
        self.update_drops(step_scale, n);
    }

    fn simulate_fluid(
        &mut self,
        step_scale: f32,
        n: usize,
        dr: &Drink,
        (inner_bot, inner_h): (f32, f32),
        (eff_ax, eff_ay): (f32, f32),
        g_eff: f32,
    ) {
        let agitation = (eff_ax.abs() + eff_ay.abs()) * dr.foam_agitate * step_scale;
        let eff_depth = (self.level * inner_h * 0.45).clamp(0.8, 14.0);

        let substeps = ((step_scale * 10.0).ceil() as usize).clamp(8, 32);
        let dt_sub = step_scale / substeps as f32;

        for _ in 0..substeps {
            let prev_vert_vel = self.vert_vel;
            let k_vert = if self.vert_off > 0.0 { 0.35 } else { 0.14 };
            self.vert_vel +=
                (-k_vert * self.vert_off - 0.14 * self.vert_vel - eff_ay * 0.045) * dt_sub;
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
                let visc = dr.visc
                    * (self.fluid.fluid_u[i - 1] - 2.0 * self.fluid.fluid_u[i]
                        + self.fluid.fluid_u[i + 1]);
                self.fluid.fluid_u[i] += dt_sub
                    * (-g_eff * (self.fluid.fluid_h[i] - self.fluid.fluid_h[i - 1]) + ax_force
                        - dr.drag * self.fluid.fluid_u[i]
                        + visc);
                self.fluid.fluid_u[i] = self.fluid.fluid_u[i].clamp(-3.8, 3.8);
            }

            let ay_shear = eff_ay * 0.024 + rebound;
            let asym = 0.12 * (self.frame as f32 * 0.23).sin();

            for i in 0..n {
                let xnorm = ((i as f32 + 0.5) / n as f32) - 0.5;
                let profile = (1.0 - 12.0 * xnorm * xnorm) + asym * xnorm;
                let dh = -dt_sub * eff_depth * (self.fluid.fluid_u[i + 1] - self.fluid.fluid_u[i])
                    + dt_sub * ay_shear * profile;
                self.fluid.fluid_h[i] += dh;

                if self.level > 0.05 {
                    let rate = dh.abs() / dt_sub.max(0.01);
                    let near_wall = i <= 2 || i >= n - 3;
                    let thresh = if near_wall {
                        dr.drop_thresh * 0.6
                    } else {
                        dr.drop_thresh
                    };
                    let chance = if near_wall {
                        dr.drop_chance
                    } else {
                        dr.drop_chance / 2
                    };
                    if (rate > thresh || rebound > 0.08)
                        && self.rng.gen_range(0..100) < chance as u32
                    {
                        let sy = inner_bot - self.level * inner_h + self.vert_off
                            - self.fluid.fluid_h[i];
                        let svx = self.fluid.fluid_u[i] * 0.22
                            + (self.rng.gen_range(0.0..100.0) / 50.0 - 1.0) * 0.55;
                        let svx = if i <= 2 {
                            svx.abs() + 0.2
                        } else if i >= n - 3 {
                            -svx.abs() - 0.2
                        } else {
                            svx
                        };
                        let svy = -0.45 - (rate * 0.9 + rebound * 1.5).clamp(0.1, 1.4);
                        let sx = i as f32 + 0.5;
                        self.fluid
                            .spawn_drop(sx, sy, svx, svy, self.rng.gen_bool(1.0 / 3.0));
                    }
                }
            }
        }

        // Clamp height
        let mean_h = self.fluid.fluid_h[..n].iter().sum::<f32>() / n as f32;
        let h_lim = inner_h * 0.55;
        for height in &mut self.fluid.fluid_h[..n] {
            *height = (*height - mean_h).clamp(-h_lim, h_lim);
        }

        // Foam advection
        for i in 1..n {
            let flux = self.fluid.fluid_u[i]
                * step_scale
                * dr.foam_advect
                * if self.fluid.fluid_u[i] > 0.0 {
                    self.fluid.foam_col[i - 1]
                } else {
                    self.fluid.foam_col[i]
                };
            let max_f = 0.40
                * if self.fluid.fluid_u[i] > 0.0 {
                    self.fluid.foam_col[i - 1]
                } else {
                    self.fluid.foam_col[i]
                };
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
            self.fluid.foam_col[i] +=
                agitation * (0.6 + 0.8 * (self.rng.gen_range(0.0..100.0) / 100.0));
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
            let edge = (2.0 * (i as f32 + 0.5) / n as f32 - 1.0).abs();
            let meniscus = 0.35 * edge.powi(8);
            self.fluid.surf[i] = base + self.vert_off - sm - meniscus;
            if self.fluid.surf[i] > inner_bot {
                self.fluid.surf[i] = inner_bot;
            }
            let foam_th = self.fluid.foam_col[i];
            self.fluid.ftop[i] = self.fluid.surf[i]
                - foam_th * (0.9 + 0.15 * (i as f32 * 0.7 + self.frame as f32 * 0.04).sin());
        }
    }

    fn spawn_bubbles(&mut self, n: usize, dr: &Drink, inner_bot: f32, acceleration: f32) {
        if self.level <= 0.05 {
            return;
        }
        let spawn_chance = (dr.bubble_rate as f32 + (acceleration * 3.5).min(65.0)) as u32;
        for _k in 0..3 {
            if self.rng.gen_range(0u32..100) >= spawn_chance {
                continue;
            }
            for b in self.fluid.bubbles.iter_mut() {
                if b.active {
                    continue;
                }
                b.active = true;
                let site = SITE_FRAC[self.rng.gen_range(0..N_SITES)];
                let spread = self.rng.gen_range(-0.012..0.012);
                b.x = ((site + spread) * n as f32).clamp(0.5, n as f32 - 0.5);
                let surface = self.fluid.surf[b.x as usize];
                b.y = if dr.fine_bubbles && !(0.14..=0.86).contains(&site) {
                    // A stout's side currents carry some fine bubbles down from the head.
                    surface + (inner_bot - surface) * self.rng.gen_range(0.2..0.7)
                } else {
                    inner_bot - 0.3
                };
                b.vy = (0.04 + self.rng.gen_range(0.0..45.0) / 1000.0) * dr.bubble_speed;
                b.phase = self.rng.gen_range(0.0..62.8);
                break;
            }
        }
    }

    fn update_bubbles(
        &mut self,
        step_scale: f32,
        n: usize,
        inner_bot: f32,
        dr: &Drink,
        g_ratio: f32,
    ) {
        for row in &mut self.fluid.bubmap[..inner_bot as usize] {
            row[..n].fill(BubbleKind::None);
        }

        for b in self.fluid.bubbles.iter_mut() {
            if !b.active {
                continue;
            }
            let ci = b.x as usize;
            let ci = if ci >= n { n - 1 } else { ci };
            let u_loc = 0.5 * (self.fluid.fluid_u[ci] + self.fluid.fluid_u[ci + 1]);
            b.x += u_loc * 0.12 * step_scale;
            b.x = b.x.clamp(0.5, n as f32 - 0.5);
            let edge = (2.0 * b.x / n as f32 - 1.0).abs();
            let side_current = ((edge - 0.65) / 0.35).max(0.0);
            let circulation = if dr.fine_bubbles {
                0.025 - 0.16 * side_current.powi(2)
            } else {
                0.0
            };
            b.y -= (b.vy * g_ratio.clamp(0.25, 2.2) + circulation) * step_scale;
            b.vy = (b.vy * (1.0 + 0.012 * step_scale)).min(0.50 * dr.bubble_speed);
            b.phase += 0.15 * step_scale;

            if b.y < self.fluid.surf[ci] + 0.3 {
                b.active = false;
                self.fluid.foam_col[ci] += if dr.fine_bubbles { 0.008 } else { 0.018 };
                continue;
            }
            if b.y >= inner_bot {
                b.active = false;
                continue;
            }

            let bx = (b.x + b.phase.sin() * 0.35) as i32;
            let by = b.y as i32;
            if bx >= 0 && bx < n as i32 && by >= OCEAN_TOP as i32 && by < inner_bot as i32 {
                self.fluid.bubmap[by as usize][bx as usize] =
                    if b.vy < if dr.fine_bubbles { 0.15 } else { 0.14 } {
                        BubbleKind::Tiny
                    } else if dr.fine_bubbles || b.vy < 0.30 {
                        BubbleKind::Small
                    } else {
                        BubbleKind::Large
                    };
            }
        }
    }

    fn update_drops(&mut self, step_scale: f32, n: usize) {
        for d in self.fluid.drops.iter_mut() {
            if !d.active {
                continue;
            }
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
            } else if d.y < OCEAN_TOP as f32 {
                d.y = OCEAN_TOP as f32;
                d.vy = d.vy.abs() * 0.35;
            }
        }
    }
}

fn interpolate(values: &[f32], index: f32) -> f32 {
    let edge = values.len() - 1;
    let index = index.clamp(0.0, edge as f32);
    let left = index as usize;
    let right = (left + 1).min(edge);
    values[left] + (values[right] - values[left]) * (index - left as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_preserves_wave_shape_and_particle_positions() {
        let mut sim = Simulation::new();
        sim.resize(40, 24);
        for (x, height) in sim.fluid.fluid_h[..40].iter_mut().enumerate() {
            *height = x as f32 / 10.0;
        }
        sim.fluid.bubbles[0].active = true;
        sim.fluid.bubbles[0].x = 20.0;
        sim.fluid.bubbles[0].y = 15.0;
        sim.resize(80, 47);

        assert!((sim.fluid.fluid_h[40] - 3.95).abs() < 0.001);
        assert_eq!(sim.fluid.bubbles[0].x, 40.0);
        assert_eq!(sim.fluid.bubbles[0].y, 29.0);
        assert_eq!(sim.fluid.fluid_u[80], 0.0);
        assert_eq!(sim.level, 0.72);
    }

    #[test]
    fn fine_bubbles_descend_near_the_glass_and_rise_in_the_center() {
        let mut sim = Simulation::new();
        sim.resize(80, 24);
        sim.fluid.surf[..80].fill(8.0);
        for (bubble, x) in sim.fluid.bubbles.iter_mut().zip([2.0, 40.0]) {
            bubble.active = true;
            bubble.x = x;
            bubble.y = 14.0;
            bubble.vy = 0.03;
        }
        sim.update_bubbles(1.0, 80, 24.0, &DRINK_IRISH, 1.0);

        assert!(sim.fluid.bubbles[0].y > 14.0);
        assert!(sim.fluid.bubbles[1].y < 14.0);
    }

    #[test]
    fn legacy_drink_controls_apply_in_order() {
        let mut sim = Simulation::new();
        assert_eq!(sim.drink_idx, 2);
        assert_eq!(sim.fluid.foam_col[0], DRINK_CZECH.foam_init);
        assert!(!sim.pouring);
        for command in [
            Command::Select(3),
            Command::Next,
            Command::Drink,
            Command::Drink,
        ] {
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
    fn drinking_to_empty_then_refilling_restores_the_glass() {
        let mut sim = Simulation::new();
        sim.resize(40, 24);
        for _ in 0..20 {
            sim.apply(Command::Drink, 40);
        }
        for _ in 0..400 {
            sim.step(1.0 / 60.0, 40, 24);
        }
        assert!(sim.is_empty);
        assert_eq!(sim.level, 0.0);

        sim.apply(Command::Refill, 40);
        for _ in 0..400 {
            sim.step(1.0 / 60.0, 40, 24);
        }
        assert!(!sim.is_empty);
        assert!(sim.level > 0.5);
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
