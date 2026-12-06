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

/// A bubble glyph stored in the per-cell bubble map.
///
/// Keeping this as a small `Copy` enum avoids allocating a `&'static str`
/// for every terminal cell.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BubbleKind {
    #[default]
    None,
    Tiny,
    Small,
    Large,
}

impl BubbleKind {
    pub const fn glyph(self) -> &'static str {
        match self {
            Self::None => " ",
            Self::Tiny => "·",
            Self::Small => "°",
            Self::Large => "o",
        }
    }
}

pub struct FluidState {
    pub fluid_h: [f32; crate::types::MAX_COLS],
    pub fluid_u: [f32; crate::types::MAX_COLS + 1],
    pub foam_col: [f32; crate::types::MAX_COLS],
    pub surf: [f32; crate::types::MAX_COLS],
    pub ftop: [f32; crate::types::MAX_COLS],
    pub bubbles: [Bubble; crate::types::MAX_BUBBLES],
    pub drops: [Drop; crate::types::MAX_DROPS],
    pub bubmap: Vec<[BubbleKind; crate::types::MAX_COLS]>,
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
            bubmap: vec![[BubbleKind::None; crate::types::MAX_COLS]; crate::types::MAX_ROWS],
        }
    }

    pub fn reset(&mut self, foam_val: f32) {
        self.fluid_h = [0.0; crate::types::MAX_COLS];
        self.fluid_u = [0.0; crate::types::MAX_COLS + 1];
        self.foam_col.fill(foam_val);
        self.bubbles.fill(Bubble::default());
        self.drops.fill(Drop::default());
        self.bubmap.fill([BubbleKind::None; crate::types::MAX_COLS]);
    }

    pub fn spawn_drop(&mut self, x: f32, y: f32, vx: f32, vy: f32, is_foam: bool) {
        if let Some(drop) = self.drops.iter_mut().find(|drop| !drop.active) {
            *drop = Drop {
                x,
                y,
                vx,
                vy,
                is_foam,
                active: true,
            };
        }
    }
}
