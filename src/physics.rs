// physics.rs — Bubble, Drop, and fluid simulation state

#[derive(Debug, Clone, Copy, Default)]
pub struct Bubble {
    pub x: f32,
    pub y: f32,
    pub vy: f32,
    pub phase: f32,
    pub active: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Drop {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub is_foam: bool,
    pub active: bool,
}

pub struct FluidState {
    pub fluid_h: [f32; crate::types::MAX_COLS],
    pub fluid_u: [f32; crate::types::MAX_COLS + 1],
    pub foam_col: [f32; crate::types::MAX_COLS],
    pub surf: [f32; crate::types::MAX_COLS],
    pub ftop: [f32; crate::types::MAX_COLS],
    pub bubbles: [Bubble; crate::types::MAX_BUBBLES],
    pub drops: [Drop; crate::types::MAX_DROPS],
    pub bubmap: [[&'static str; crate::types::MAX_COLS]; crate::types::MAX_ROWS],
}

impl FluidState {
    pub fn new() -> Self {
        Self {
            fluid_h: [0.0; crate::types::MAX_COLS],
            fluid_u: [0.0; crate::types::MAX_COLS + 1],
            foam_col: [0.0; crate::types::MAX_COLS],
            surf: [0.0; crate::types::MAX_COLS],
            ftop: [0.0; crate::types::MAX_COLS],
            bubbles: core::array::from_fn(|_| Bubble::default()),
            drops: core::array::from_fn(|_| Drop::default()),
            bubmap: core::array::from_fn(|_| core::array::from_fn(|_| "")),
        }
    }

    pub fn reset(&mut self, foam_val: f32) {
        self.fluid_h = [0.0; crate::types::MAX_COLS];
        self.fluid_u = [0.0; crate::types::MAX_COLS + 1];
        for i in 0..crate::types::MAX_COLS {
            self.foam_col[i] = foam_val;
        }
        for i in 0..crate::types::MAX_BUBBLES {
            self.bubbles[i].active = false;
        }
        for i in 0..crate::types::MAX_DROPS {
            self.drops[i].active = false;
        }
        for row in self.bubmap.iter_mut() {
            for cell in row.iter_mut() {
                *cell = "";
            }
        }
    }

    pub fn spawn_drop(&mut self, x: f32, y: f32, vx: f32, vy: f32, is_foam: bool) {
        for i in 0..crate::types::MAX_DROPS {
            if !self.drops[i].active {
                self.drops[i].active = true;
                self.drops[i].x = x;
                self.drops[i].y = y;
                self.drops[i].vx = vx;
                self.drops[i].vy = vy;
                self.drops[i].is_foam = is_foam;
                return;
            }
        }
    }
}
