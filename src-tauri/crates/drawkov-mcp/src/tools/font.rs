//! Built-in 5×7 pixel font for the `draw_text` tool.
//!
//! [`FONT_5X7`] holds one bitmap per printable ASCII code point (`0x20`..=`0x7E`,
//! 95 glyphs). Each glyph is 7 rows top-to-bottom; each row is a `u8` whose low
//! 5 bits describe the columns left-to-right: `0x10` = leftmost column,
//! `0x08`, `0x04`, `0x02`, `0x01` = rightmost column. Bits above `0x10` are
//! unused (always zero).
//!
//! [`layout_text`] rasterises a string into lit `(x, y)` pixel coordinates,
//! scaling each glyph pixel into a `scale`×`scale` block and advancing
//! `5 * scale + letter_spacing` columns per character. Code points outside the
//! printable range render as a blank space.

/// 5×7 bitmap font, ASCII `0x20`..=`0x7E` (95 glyphs), row-major.
///
/// `FONT_5X7[c - 0x20]` is the glyph for byte `c`. Each of the 7 rows uses the
/// low 5 bits (`0x10` = leftmost column .. `0x01` = rightmost column).
#[rustfmt::skip]
pub(crate) const FONT_5X7: [[u8; 7]; 95] = [
    // 0x20 ' '
    [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000],
    // 0x21 '!'
    [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
    // 0x22 '"'
    [0b01010, 0b01010, 0b01010, 0b00000, 0b00000, 0b00000, 0b00000],
    // 0x23 '#'
    [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
    // 0x24 '$'
    [0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100],
    // 0x25 '%'
    [0b11000, 0b11001, 0b00010, 0b00100, 0b01000, 0b10011, 0b00011],
    // 0x26 '&'
    [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101],
    // 0x27 '\''
    [0b00100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000],
    // 0x28 '('
    [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
    // 0x29 ')'
    [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
    // 0x2A '*'
    [0b00000, 0b00100, 0b10101, 0b01110, 0b10101, 0b00100, 0b00000],
    // 0x2B '+'
    [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
    // 0x2C ','
    [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
    // 0x2D '-'
    [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
    // 0x2E '.'
    [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
    // 0x2F '/'
    [0b00001, 0b00010, 0b00100, 0b00100, 0b00100, 0b01000, 0b10000],
    // 0x30 '0'
    [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
    // 0x31 '1'
    [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
    // 0x32 '2'
    [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
    // 0x33 '3'
    [0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110],
    // 0x34 '4'
    [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
    // 0x35 '5'
    [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
    // 0x36 '6'
    [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
    // 0x37 '7'
    [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
    // 0x38 '8'
    [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
    // 0x39 '9'
    [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
    // 0x3A ':'
    [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000],
    // 0x3B ';'
    [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b00100, 0b01000],
    // 0x3C '<'
    [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
    // 0x3D '='
    [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000],
    // 0x3E '>'
    [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
    // 0x3F '?'
    [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b00000, 0b00100],
    // 0x40 '@'
    [0b01110, 0b10001, 0b00001, 0b01101, 0b10101, 0b10101, 0b01110],
    // 0x41 'A'
    [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
    // 0x42 'B'
    [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
    // 0x43 'C'
    [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
    // 0x44 'D'
    [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
    // 0x45 'E'
    [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
    // 0x46 'F'
    [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
    // 0x47 'G'
    [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
    // 0x48 'H'
    [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
    // 0x49 'I'
    [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
    // 0x4A 'J'
    [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
    // 0x4B 'K'
    [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
    // 0x4C 'L'
    [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
    // 0x4D 'M'
    [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
    // 0x4E 'N'
    [0b10001, 0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001],
    // 0x4F 'O'
    [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
    // 0x50 'P'
    [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
    // 0x51 'Q'
    [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
    // 0x52 'R'
    [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
    // 0x53 'S'
    [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
    // 0x54 'T'
    [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
    // 0x55 'U'
    [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
    // 0x56 'V'
    [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
    // 0x57 'W'
    [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
    // 0x58 'X'
    [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
    // 0x59 'Y'
    [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
    // 0x5A 'Z'
    [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
    // 0x5B '['
    [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
    // 0x5C '\\'
    [0b10000, 0b01000, 0b00100, 0b00100, 0b00100, 0b00010, 0b00001],
    // 0x5D ']'
    [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
    // 0x5E '^'
    [0b00100, 0b01010, 0b10001, 0b00000, 0b00000, 0b00000, 0b00000],
    // 0x5F '_'
    [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
    // 0x60 '`'
    [0b01000, 0b00100, 0b00010, 0b00000, 0b00000, 0b00000, 0b00000],
    // 0x61 'a'
    [0b00000, 0b00000, 0b01110, 0b00001, 0b01111, 0b10001, 0b01111],
    // 0x62 'b'
    [0b10000, 0b10000, 0b10110, 0b11001, 0b10001, 0b10001, 0b11110],
    // 0x63 'c'
    [0b00000, 0b00000, 0b01110, 0b10001, 0b10000, 0b10001, 0b01110],
    // 0x64 'd'
    [0b00001, 0b00001, 0b01101, 0b10011, 0b10001, 0b10001, 0b01111],
    // 0x65 'e'
    [0b00000, 0b00000, 0b01110, 0b10001, 0b11111, 0b10000, 0b01110],
    // 0x66 'f'
    [0b00110, 0b01001, 0b01000, 0b11100, 0b01000, 0b01000, 0b01000],
    // 0x67 'g'
    [0b00000, 0b01111, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110],
    // 0x68 'h'
    [0b10000, 0b10000, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001],
    // 0x69 'i'
    [0b00100, 0b00000, 0b01100, 0b00100, 0b00100, 0b00100, 0b01110],
    // 0x6A 'j'
    [0b00010, 0b00000, 0b00110, 0b00010, 0b00010, 0b10010, 0b01100],
    // 0x6B 'k'
    [0b10000, 0b10000, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010],
    // 0x6C 'l'
    [0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
    // 0x6D 'm'
    [0b00000, 0b00000, 0b11010, 0b10101, 0b10101, 0b10001, 0b10001],
    // 0x6E 'n'
    [0b00000, 0b00000, 0b10110, 0b11001, 0b10001, 0b10001, 0b10001],
    // 0x6F 'o'
    [0b00000, 0b00000, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110],
    // 0x70 'p'
    [0b00000, 0b00000, 0b11110, 0b10001, 0b11110, 0b10000, 0b10000],
    // 0x71 'q'
    [0b00000, 0b00000, 0b01101, 0b10011, 0b01111, 0b00001, 0b00001],
    // 0x72 'r'
    [0b00000, 0b00000, 0b10110, 0b11001, 0b10000, 0b10000, 0b10000],
    // 0x73 's'
    [0b00000, 0b00000, 0b01111, 0b10000, 0b01110, 0b00001, 0b11110],
    // 0x74 't'
    [0b01000, 0b01000, 0b11100, 0b01000, 0b01000, 0b01001, 0b00110],
    // 0x75 'u'
    [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b10011, 0b01101],
    // 0x76 'v'
    [0b00000, 0b00000, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
    // 0x77 'w'
    [0b00000, 0b00000, 0b10001, 0b10001, 0b10101, 0b10101, 0b01010],
    // 0x78 'x'
    [0b00000, 0b00000, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001],
    // 0x79 'y'
    [0b00000, 0b00000, 0b10001, 0b10001, 0b01111, 0b00001, 0b01110],
    // 0x7A 'z'
    [0b00000, 0b00000, 0b11111, 0b00010, 0b00100, 0b01000, 0b11111],
    // 0x7B '{'
    [0b00010, 0b00100, 0b00100, 0b01000, 0b00100, 0b00100, 0b00010],
    // 0x7C '|'
    [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
    // 0x7D '}'
    [0b01000, 0b00100, 0b00100, 0b00010, 0b00100, 0b00100, 0b01000],
    // 0x7E '~'
    [0b00000, 0b00000, 0b01000, 0b10101, 0b00010, 0b00000, 0b00000],
];

/// Glyph cell width in font pixels (before scaling).
pub(crate) const GLYPH_W: u32 = 5;

/// Rasterise `text` into the lit `(x, y)` pixel coordinates, rendered with the
/// top-left of the first glyph at `(origin_x, origin_y)`.
///
/// Each lit glyph pixel becomes a `scale`×`scale` block; the cursor advances
/// `GLYPH_W * scale + letter_spacing` columns per character. `scale` is treated
/// as at least 1. Code points outside `0x20..=0x7E` render as a blank space.
/// Arithmetic saturates, so pathological inputs never panic (out-of-canvas
/// coordinates are filtered by the caller).
pub(crate) fn layout_text(
    text: &str,
    origin_x: u32,
    origin_y: u32,
    scale: u32,
    letter_spacing: u32,
) -> Vec<(u32, u32)> {
    let scale = scale.max(1);
    let advance = GLYPH_W.saturating_mul(scale).saturating_add(letter_spacing);
    let mut out = Vec::new();
    for (ci, ch) in text.chars().enumerate() {
        let code = ch as u32;
        let idx = if (0x20..=0x7E).contains(&code) {
            (code - 0x20) as usize
        } else {
            0 // blank space for anything outside printable ASCII
        };
        let glyph = &FONT_5X7[idx];
        let char_x = origin_x.saturating_add((ci as u32).saturating_mul(advance));
        for (row, bits) in glyph.iter().enumerate() {
            let base_y = origin_y.saturating_add((row as u32).saturating_mul(scale));
            for col in 0..GLYPH_W {
                // 0x10 = leftmost column .. 0x01 = rightmost column.
                let mask = 0x10u8 >> col;
                if bits & mask == 0 {
                    continue;
                }
                let base_x = char_x.saturating_add(col.saturating_mul(scale));
                for dy in 0..scale {
                    let py = base_y.saturating_add(dy);
                    for dx in 0..scale {
                        out.push((base_x.saturating_add(dx), py));
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn set_of(coords: Vec<(u32, u32)>) -> HashSet<(u32, u32)> {
        coords.into_iter().collect()
    }

    #[test]
    fn table_has_95_glyphs() {
        assert_eq!(FONT_5X7.len(), 95);
        // Every row only uses the low 5 bits.
        for glyph in FONT_5X7.iter() {
            for row in glyph.iter() {
                assert_eq!(row & !0x1F, 0, "glyph row used bits above 0x10");
            }
        }
    }

    #[test]
    fn only_space_is_blank() {
        // Index 0 is space (0x20) and must be empty; every other glyph must
        // have at least one lit pixel so no printable char renders invisibly.
        assert!(FONT_5X7[0].iter().all(|r| *r == 0), "space must be blank");
        for (i, glyph) in FONT_5X7.iter().enumerate().skip(1) {
            assert!(
                glyph.iter().any(|r| *r != 0),
                "glyph index {i} (char {:?}) has no lit pixels",
                (0x20u8 + i as u8) as char
            );
        }
    }

    #[test]
    fn glyph_a_key_pixels_scale_1() {
        // 'A' at origin, scale 1, spacing irrelevant for a single glyph.
        let lit = set_of(layout_text("A", 0, 0, 1, 1));
        // Row 0 = 0b01110 → columns 1,2,3.
        assert!(lit.contains(&(1, 0)));
        assert!(lit.contains(&(2, 0)));
        assert!(lit.contains(&(3, 0)));
        assert!(!lit.contains(&(0, 0)));
        assert!(!lit.contains(&(4, 0)));
        // Row 3 = 0b11111 → the full crossbar.
        for x in 0..5 {
            assert!(lit.contains(&(x, 3)), "crossbar pixel ({x},3) missing");
        }
        // Row 6 = 0b10001 → the two legs.
        assert!(lit.contains(&(0, 6)));
        assert!(lit.contains(&(4, 6)));
        assert!(!lit.contains(&(2, 6)));
    }

    #[test]
    fn glyph_zero_key_pixels_scale_1() {
        // '0' = index 0x10; row 0 = 0b01110, row 3 = 0b10101 (diagonal dot).
        let lit = set_of(layout_text("0", 0, 0, 1, 1));
        assert!(lit.contains(&(1, 0)));
        assert!(lit.contains(&(2, 0)));
        assert!(lit.contains(&(3, 0)));
        // Middle diagonal pixel that distinguishes '0' from 'O'.
        assert!(lit.contains(&(2, 3)));
        // Sides of the ring.
        assert!(lit.contains(&(0, 1)));
        assert!(lit.contains(&(4, 1)));
    }

    #[test]
    fn layout_advances_by_glyph_width_plus_spacing() {
        // Two 'A's: the second must begin at x = 5*scale + letter_spacing.
        // Row 3 of 'A' lights column 0, so its leftmost crossbar pixel marks
        // the glyph origin. scale=1, spacing=1 → advance 6.
        let lit = set_of(layout_text("AA", 0, 0, 1, 1));
        assert!(lit.contains(&(0, 3)), "first glyph crossbar start missing");
        assert!(lit.contains(&(6, 3)), "second glyph must start at x=6");
        assert!(!lit.contains(&(5, 3)), "gap column must stay blank");

        // scale=2, spacing=3 → advance = 5*2 + 3 = 13.
        let lit2 = set_of(layout_text("AA", 0, 0, 2, 3));
        assert!(lit2.contains(&(0, 6)), "first glyph crossbar at scale 2");
        assert!(lit2.contains(&(13, 6)), "second glyph must start at x=13");
        assert!(!lit2.contains(&(12, 6)), "gap before second glyph");
    }

    #[test]
    fn non_printable_renders_as_space() {
        // A newline (0x0A) is outside the printable range → no pixels.
        assert!(layout_text("\n", 0, 0, 1, 1).is_empty());
        assert!(layout_text("", 5, 5, 2, 1).is_empty());
    }

    #[test]
    fn scale_makes_blocks() {
        // A single lit glyph pixel at scale 2 becomes a 2×2 block.
        // 'T' row 0 = 0b11111; top-left block covers (0,0),(1,0),(0,1),(1,1).
        let lit = set_of(layout_text("T", 0, 0, 2, 1));
        assert!(lit.contains(&(0, 0)));
        assert!(lit.contains(&(1, 0)));
        assert!(lit.contains(&(0, 1)));
        assert!(lit.contains(&(1, 1)));
    }
}
