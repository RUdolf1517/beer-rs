// graphics.rs — Cell representation and rendering

#![allow(dead_code)]

use crate::types::Color;

#[derive(Debug, Clone, Copy)]
pub struct Cell {
    pub fg: Color,
    pub bg: Color,
    pub glyph: [u8; 4],
    pub glyph_len: usize,
}

impl Cell {
    pub const fn default_cell() -> Self {
        Self {
            fg: Color::DEFAULT,
            bg: Color::DEFAULT,
            glyph: [b' ', 0, 0, 0],
            glyph_len: 1,
        }
    }

    pub fn is_default(&self) -> bool {
        self.fg.r < 0 && self.bg.r < 0 && self.glyph[0] == b' ' && self.glyph_len == 1
    }
}
