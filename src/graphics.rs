// graphics.rs — Cell representation and rendering

use crate::types::Color;

#[derive(Debug, Clone, Copy)]
pub struct Cell {
    pub fg: Color,
    pub bg: Color,
    glyph: [u8; 4],
    glyph_len: u8,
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

    pub fn set_glyph(&mut self, glyph: &str) {
        let bytes = glyph.as_bytes();
        self.glyph[..bytes.len()].copy_from_slice(bytes);
        self.glyph_len = bytes.len() as u8;
    }

    pub fn glyph(&self) -> &[u8] {
        &self.glyph[..usize::from(self.glyph_len)]
    }
}
