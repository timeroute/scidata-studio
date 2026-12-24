//! Renderer-agnostic pixel / path primitives.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::new(r, g, b, 255)
    }

    pub fn to_u32(self) -> u32 {
        (self.a as u32) << 24 | (self.r as u32) << 16 | (self.g as u32) << 8 | self.b as u32
    }
}

#[derive(Debug, Clone)]
pub struct Framebuffer {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<Rgba>,
}

impl Framebuffer {
    pub fn new(width: u32, height: u32, fill: Rgba) -> Self {
        Self {
            width,
            height,
            pixels: vec![fill; (width * height) as usize],
        }
    }

    pub fn set(&mut self, x: i32, y: i32, color: Rgba) {
        if x < 0 || y < 0 || x as u32 >= self.width || y as u32 >= self.height {
            return;
        }
        let idx = y as u32 * self.width + x as u32;
        self.pixels[idx as usize] = color;
    }

    /// Porter-Duff "over" blend of `color` onto the existing pixel.
    pub fn blend(&mut self, x: i32, y: i32, color: Rgba) {
        if x < 0 || y < 0 || x as u32 >= self.width || y as u32 >= self.height {
            return;
        }
        let idx = (y as u32 * self.width + x as u32) as usize;
        let src_a = color.a as f32 / 255.0;
        if src_a <= 0.0 {
            return;
        }
        if src_a >= 1.0 {
            self.pixels[idx] = color;
            return;
        }
        let dst = self.pixels[idx];
        let inv = 1.0 - src_a;
        self.pixels[idx] = Rgba::new(
            (color.r as f32 * src_a + dst.r as f32 * inv).round() as u8,
            (color.g as f32 * src_a + dst.g as f32 * inv).round() as u8,
            (color.b as f32 * src_a + dst.b as f32 * inv).round() as u8,
            (color.a as f32 + dst.a as f32 * inv)
                .round()
                .clamp(0.0, 255.0) as u8,
        );
    }

    pub fn blend_intensity(&mut self, x: i32, y: i32, color: Rgba, intensity: f32) {
        let a = (color.a as f32 * intensity.clamp(0.0, 1.0)).round() as u8;
        if a == 0 {
            return;
        }
        self.blend(x, y, Rgba::new(color.r, color.g, color.b, a));
    }

    pub fn fill_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgba) {
        let x0 = x0.max(0);
        let y0 = y0.max(0);
        let x1 = x1.min(self.width as i32);
        let y1 = y1.min(self.height as i32);
        for y in y0..y1 {
            for x in x0..x1 {
                self.set(x, y, color);
            }
        }
    }

    pub fn line(&mut self, mut x0: i32, mut y0: i32, x1: i32, y1: i32, color: Rgba) {
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.set(x0, y0, color);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    /// Xiaolin Wu antialiased line (float endpoints).
    pub fn line_aa(&mut self, mut x0: f32, mut y0: f32, mut x1: f32, mut y1: f32, color: Rgba) {
        let steep = (y1 - y0).abs() > (x1 - x0).abs();
        if steep {
            std::mem::swap(&mut x0, &mut y0);
            std::mem::swap(&mut x1, &mut y1);
        }
        if x0 > x1 {
            std::mem::swap(&mut x0, &mut x1);
            std::mem::swap(&mut y0, &mut y1);
        }
        let dx = x1 - x0;
        let dy = y1 - y0;
        let gradient = if dx.abs() < f32::EPSILON {
            1.0
        } else {
            dy / dx
        };

        let mut plot = |x: i32, y: i32, c: f32| {
            if steep {
                self.blend_intensity(y, x, color, c);
            } else {
                self.blend_intensity(x, y, color, c);
            }
        };

        let xend = x0.round();
        let yend = y0 + gradient * (xend - x0);
        let xgap = 1.0 - (x0 + 0.5).fract();
        let xpxl1 = xend as i32;
        let ypxl1 = yend.floor() as i32;
        plot(xpxl1, ypxl1, (1.0 - yend.fract()) * xgap);
        plot(xpxl1, ypxl1 + 1, yend.fract() * xgap);
        let mut intery = yend + gradient;

        let xend = x1.round();
        let yend = y1 + gradient * (xend - x1);
        let xgap = (x1 + 0.5).fract();
        let xpxl2 = xend as i32;
        let ypxl2 = yend.floor() as i32;
        plot(xpxl2, ypxl2, (1.0 - yend.fract()) * xgap);
        plot(xpxl2, ypxl2 + 1, yend.fract() * xgap);

        let mut x = xpxl1 + 1;
        while x < xpxl2 {
            plot(x, intery.floor() as i32, 1.0 - intery.fract());
            plot(x, intery.floor() as i32 + 1, intery.fract());
            intery += gradient;
            x += 1;
        }
    }

    /// Soft thick stroke: AA center plus a slight perpendicular halo.
    pub fn stroke_aa(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, color: Rgba, width: f32) {
        self.line_aa(x0, y0, x1, y1, color);
        let w = width.max(1.0);
        if w <= 1.15 {
            return;
        }
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = (dx * dx + dy * dy).sqrt().max(f32::EPSILON);
        let nx = -dy / len;
        let ny = dx / len;
        let steps = ((w - 1.0) * 2.0).ceil().max(1.0) as i32;
        for i in 1..=steps {
            let t = i as f32 / steps as f32 * (w * 0.5);
            let fade = Rgba::new(
                color.r,
                color.g,
                color.b,
                ((color.a as f32) * (1.0 - t / (w * 0.5 + 0.01)).clamp(0.0, 1.0) * 0.55) as u8,
            );
            self.line_aa(x0 + nx * t, y0 + ny * t, x1 + nx * t, y1 + ny * t, fade);
            self.line_aa(x0 - nx * t, y0 - ny * t, x1 - nx * t, y1 - ny * t, fade);
        }
    }

    pub fn as_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() * 4);
        for p in &self.pixels {
            out.extend_from_slice(&[p.r, p.g, p.b, p.a]);
        }
        out
    }
}

pub trait PlotRenderer {
    fn resize(&mut self, width: u32, height: u32);
    fn clear(&mut self, color: Rgba);
    fn framebuffer(&self) -> &Framebuffer;
}
