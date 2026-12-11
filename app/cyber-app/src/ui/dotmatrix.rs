use rune::{Color, El, Shape, canvas_with};

use crate::tokens::Tokens;

pub const COLS: usize = 5;
pub const ROWS: usize = 7;

fn glyph(c: char) -> Option<[u8; ROWS]> {
    Some(match c {
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
        ],
        '.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        '%' => [
            0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        '-' => [0, 0, 0, 0b01110, 0, 0, 0],
        ' ' => [0; ROWS],
        _ => return None,
    })
}

pub fn lit(c: char, col: usize, row: usize) -> Option<bool> {
    glyph(c).map(|g| g[row] & (1 << (COLS - 1 - col)) != 0)
}

pub fn size_of(text: &str, dot: f32, gap: f32) -> (f32, f32) {
    let n = text.chars().count();
    let pitch = dot + gap;
    let glyph_w = COLS as f32 * pitch - gap;
    let w = if n == 0 {
        0.0
    } else {
        n as f32 * glyph_w + (n - 1) as f32 * 2.0 * pitch
    };
    (w, ROWS as f32 * pitch - gap)
}

pub fn dotmatrix(t: &Tokens, text: &str, dot: f32, gap: f32, lit_colour: Color) -> El {
    let (w, h) = size_of(text, dot, gap);
    let unlit = t.tick_unlit;
    let chars: Vec<char> = text.chars().collect();
    canvas_with(move |_, _| {
        let pitch = dot + gap;
        let glyph_w = COLS as f32 * pitch - gap;
        let mut shape = Shape::with_capacity(chars.len() * COLS * ROWS);
        for (i, &c) in chars.iter().enumerate() {
            let x0 = i as f32 * (glyph_w + 2.0 * pitch);
            for row in 0..ROWS {
                for col in 0..COLS {
                    let on = lit(c, col, row).unwrap_or(false);
                    let colour = if on { lit_colour } else { unlit };
                    shape = shape.rounded_rect(
                        [x0 + col as f32 * pitch, row as f32 * pitch, dot, dot],
                        dot / 2.0,
                        colour,
                    );
                }
            }
        }
        shape
    })
    .size(w, h)
    .role("img")
    .label(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_digit_lights_something_and_fits_five_by_seven() {
        for c in '0'..='9' {
            let lit_dots = (0..ROWS)
                .flat_map(|r| (0..COLS).map(move |col| (r, col)))
                .filter(|&(r, col)| lit(c, col, r) == Some(true))
                .count();
            assert!(lit_dots >= 8, "{c} has {lit_dots} lit dots");
        }
    }

    #[test]
    fn the_size_follows_the_glyph_count() {
        let (w, h) = size_of("21", 4.0, 2.0);
        assert!((w - (2.0 * 28.0 + 12.0)).abs() < 1e-4, "{w}");
        assert!((h - (7.0 * 6.0 - 2.0)).abs() < 1e-4, "{h}");
        assert_eq!(size_of("", 4.0, 2.0).0, 0.0);
    }

    #[test]
    fn a_character_without_a_glyph_is_unlit() {
        assert_eq!(lit('z', 0, 0), None);
    }
}
