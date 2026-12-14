use render_api::{Framebuffer, PlotRenderer, Rgba};

#[derive(Clone)]
pub struct CpuRenderer {
    fb: Framebuffer,
}

impl CpuRenderer {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            fb: Framebuffer::new(width.max(1), height.max(1), Rgba::rgb(18, 22, 28)),
        }
    }
}

impl PlotRenderer for CpuRenderer {
    fn resize(&mut self, width: u32, height: u32) {
        if self.fb.width != width || self.fb.height != height {
            self.fb = Framebuffer::new(width.max(1), height.max(1), Rgba::rgb(18, 22, 28));
        }
    }

    fn clear(&mut self, color: Rgba) {
        for p in &mut self.fb.pixels {
            *p = color;
        }
    }

    fn framebuffer(&self) -> &Framebuffer {
        &self.fb
    }
}

impl CpuRenderer {
    pub fn framebuffer_mut(&mut self) -> &mut Framebuffer {
        &mut self.fb
    }
}
