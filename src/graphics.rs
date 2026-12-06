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
        debug_assert!(
            bytes.len() <= self.glyph.len(),
            "a terminal glyph must fit in four UTF-8 bytes"
        );
        let length = bytes.len().min(self.glyph.len());
        self.glyph[..length].copy_from_slice(&bytes[..length]);
        self.glyph_len = length as u8;
    }

    pub fn glyph(&self) -> &[u8] {
        &self.glyph[..usize::from(self.glyph_len)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_single_and_multibyte_glyphs() {
        let mut cell = Cell::default_cell();
        assert_eq!(cell.glyph(), b" ");

        cell.set_glyph("°");
        assert_eq!(cell.glyph(), "°".as_bytes());

        cell.set_glyph("█");
        assert_eq!(cell.glyph(), "█".as_bytes());
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "must fit in four UTF-8 bytes")]
    fn rejects_oversized_glyphs_in_debug_builds() {
        let mut cell = Cell::default_cell();
        cell.set_glyph("12345");
    }
}
