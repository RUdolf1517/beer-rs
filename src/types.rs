// types.rs — Drink profile and simulation types

const fn channel(value: i16) -> i16 {
    if value < 0 {
        0
    } else if value > 255 {
        255
    } else {
        value
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: i16,
    pub g: i16,
    pub b: i16,
}

impl Color {
    pub const DEFAULT: Self = Self {
        r: -1,
        g: -1,
        b: -1,
    };

    pub const fn new(r: i16, g: i16, b: i16) -> Self {
        Self {
            r: channel(r),
            g: channel(g),
            b: channel(b),
        }
    }

    pub fn shade(self, d: i16) -> Self {
        Self::new(
            (self.r as i32 + d as i32).clamp(0, 255) as i16,
            (self.g as i32 + d as i32).clamp(0, 255) as i16,
            (self.b as i32 + d as i32).clamp(0, 255) as i16,
        )
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        Self::new(
            (self.r as f32 + (other.r as f32 - self.r as f32) * t) as i16,
            (self.g as f32 + (other.g as f32 - self.g as f32) * t) as i16,
            (self.b as f32 + (other.b as f32 - self.b as f32) * t) as i16,
        )
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Drink {
    pub name: &'static str,
    pub beer_hi: Color,
    pub beer_lo: Color,
    pub foam_hi: Color,
    pub foam_lo: Color,
    pub bubble_col: Color,
    pub drop_col: Color,
    pub foam_drop_col: Color,

    pub g_base: f32,
    pub drag: f32,
    pub visc: f32,
    pub accel_gain: f32,

    pub foam_init: f32,
    pub foam_base: f32,
    pub foam_max: f32,
    pub foam_agitate: f32,
    pub foam_decay: f32,
    pub foam_advect: f32,

    pub drop_thresh: f32,
    pub drop_chance: u8,
    pub bubble_rate: u8,
    pub bubble_speed: f32,
    pub fine_bubbles: bool,
}

pub const DRINK_IRISH: Drink = Drink {
    name: "Irish Beer",
    beer_hi: Color::new(42, 20, 10),
    beer_lo: Color::new(10, 5, 3),
    foam_hi: Color::new(248, 240, 222),
    foam_lo: Color::new(216, 192, 152),
    bubble_col: Color::new(196, 162, 118),
    drop_col: Color::new(68, 32, 14),
    foam_drop_col: Color::new(246, 238, 218),
    g_base: 0.70,
    drag: 0.048,
    visc: 0.14,
    accel_gain: 0.85,
    foam_init: 1.8,
    foam_base: 1.35,
    foam_max: 5.2,
    foam_agitate: 0.0020,
    foam_decay: 0.0005,
    foam_advect: 0.014,
    drop_thresh: 0.34,
    drop_chance: 16,
    bubble_rate: 30,
    bubble_speed: 0.45,
    fine_bubbles: true,
};

pub const DRINK_GERMAN: Drink = Drink {
    name: "German Beer",
    beer_hi: Color::new(244, 178, 36),
    beer_lo: Color::new(190, 108, 16),
    foam_hi: Color::new(255, 255, 252),
    foam_lo: Color::new(240, 230, 198),
    bubble_col: Color::new(255, 250, 210),
    drop_col: Color::new(245, 180, 38),
    foam_drop_col: Color::new(255, 255, 250),
    g_base: 0.88,
    drag: 0.026,
    visc: 0.06,
    accel_gain: 1.0,
    foam_init: 1.5,
    foam_base: 0.85,
    foam_max: 6.2,
    foam_agitate: 0.0048,
    foam_decay: 0.0011,
    foam_advect: 0.026,
    drop_thresh: 0.24,
    drop_chance: 32,
    bubble_rate: 20,
    bubble_speed: 0.95,
    fine_bubbles: false,
};

pub const DRINK_CZECH: Drink = Drink {
    name: "Czech Beer",
    beer_hi: Color::new(252, 206, 32),
    beer_lo: Color::new(212, 140, 12),
    foam_hi: Color::new(255, 253, 244),
    foam_lo: Color::new(242, 228, 188),
    bubble_col: Color::new(255, 255, 225),
    drop_col: Color::new(252, 206, 35),
    foam_drop_col: Color::new(255, 252, 240),
    g_base: 1.05,
    drag: 0.020,
    visc: 0.04,
    accel_gain: 1.12,
    foam_init: 1.1,
    foam_base: 0.65,
    foam_max: 4.6,
    foam_agitate: 0.0032,
    foam_decay: 0.0016,
    foam_advect: 0.030,
    drop_thresh: 0.20,
    drop_chance: 38,
    bubble_rate: 26,
    bubble_speed: 1.20,
    fine_bubbles: false,
};

pub const DRINK_KVASS: Drink = Drink {
    name: "Kvass",
    beer_hi: Color::new(148, 72, 18),
    beer_lo: Color::new(68, 28, 6),
    foam_hi: Color::new(236, 214, 174),
    foam_lo: Color::new(186, 140, 88),
    bubble_col: Color::new(255, 232, 175),
    drop_col: Color::new(155, 78, 20),
    foam_drop_col: Color::new(236, 212, 170),
    g_base: 1.18,
    drag: 0.016,
    visc: 0.03,
    accel_gain: 1.25,
    foam_init: 0.7,
    foam_base: 0.18,
    foam_max: 4.5,
    foam_agitate: 0.0055,
    foam_decay: 0.0045,
    foam_advect: 0.035,
    drop_thresh: 0.16,
    drop_chance: 48,
    bubble_rate: 42,
    bubble_speed: 1.45,
    fine_bubbles: false,
};

pub const DRINKS: &[Drink] = &[DRINK_IRISH, DRINK_GERMAN, DRINK_CZECH, DRINK_KVASS];

// Simulation constants
pub const OCEAN_TOP: usize = 1;
pub const MAX_COLS: usize = 512;
pub const MAX_ROWS: usize = 200;
pub const MAX_BUBBLES: usize = 240;
pub const MAX_DROPS: usize = 256;
pub const N_SITES: usize = 12;

// Bubble glyphs (8 levels for cava)
pub const CAVA_BLOCKS: [&str; 9] = [
    " ", "\u{2581}", "\u{2582}", "\u{2583}", "\u{2584}", "\u{2585}", "\u{2586}", "\u{2587}",
    "\u{2588}",
];

// Site fractions for bubble spawning
pub const SITE_FRAC: [f32; N_SITES] = [
    0.04, 0.11, 0.19, 0.28, 0.37, 0.46, 0.54, 0.63, 0.72, 0.81, 0.89, 0.96,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_channels_are_clamped() {
        assert_eq!(
            Color::new(-10, 300, 42),
            Color {
                r: 0,
                g: 255,
                b: 42
            }
        );
        assert_eq!(Color::new(0, 0, 0).shade(-10), Color::new(0, 0, 0));
        assert_eq!(
            Color::new(250, 250, 250).shade(10),
            Color::new(255, 255, 255)
        );
    }

    #[test]
    fn color_lerp_moves_between_endpoints() {
        let black = Color::new(0, 0, 0);
        let white = Color::new(255, 255, 255);
        assert_eq!(black.lerp(white, 0.5), Color::new(127, 127, 127));
        assert_eq!(black.lerp(white, 0.0), black);
        assert_eq!(black.lerp(white, 1.0), white);
    }
}
