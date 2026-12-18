//! Tiny 5×7 bitmap digit renderer for colorbar tick labels.

use render_api::{Framebuffer, Rgba};

/// Glyph columns: low 7 bits, bit 0 = top row (classic 5×7).
fn glyph(ch: char) -> Option<[u8; 5]> {
    Some(match ch {
        '0' => [0x3E, 0x51, 0x49, 0x45, 0x3E],
        '1' => [0x00, 0x42, 0x7F, 0x40, 0x00],
        '2' => [0x62, 0x51, 0x49, 0x49, 0x46],
        '3' => [0x22, 0x41, 0x49, 0x49, 0x36],
        '4' => [0x18, 0x14, 0x12, 0x7F, 0x10],
        '5' => [0x27, 0x45, 0x45, 0x45, 0x39],
        '6' => [0x3E, 0x49, 0x49, 0x49, 0x32],
        '7' => [0x01, 0x71, 0x09, 0x05, 0x03],
        '8' => [0x36, 0x49, 0x49, 0x49, 0x36],
        '9' => [0x26, 0x49, 0x49, 0x49, 0x3E],
        '.' => [0x00, 0x60, 0x60, 0x00, 0x00],
        '-' => [0x08, 0x08, 0x08, 0x08, 0x08],
        '+' => [0x08, 0x08, 0x3E, 0x08, 0x08],
        'e' | 'E' => [0x7F, 0x49, 0x49, 0x49, 0x41],
        ' ' => [0x00, 0x00, 0x00, 0x00, 0x00],
        _ => return None,
    })
}

/// Draw a short label with a 5×7 bitmap font. Origin is top-left of the first glyph.
pub fn draw_text_5x7(fb: &mut Framebuffer, x: i32, y: i32, text: &str, color: Rgba) {
    let mut cx = x;
    for ch in text.chars() {
        if let Some(cols) = glyph(ch) {
            for (dx, col) in cols.iter().enumerate() {
                for row in 0..7 {
                    if (col >> row) & 1 != 0 {
                        fb.set(cx + dx as i32, y + row, color);
                    }
                }
            }
            cx += 6; // 5 px glyph + 1 px gap
        } else {
            cx += 4;
        }
    }
}
