use crate::color::Color;
use crate::framebuffer::Framebuffer;
use crate::math::IVec2;

impl Framebuffer {
    pub fn draw_pixel(&mut self, p: IVec2, color: Color, alpha: u8) {
        match alpha {
            0 => return,
            255 => self.set_pixel(p, color),
            _ => self.blend_pixel(p, color, alpha),
        };
    }

    pub fn set_pixel(&mut self, p: IVec2, color: Color) {
        if let Some(pixel) = self.pixel_mut(p) {
            *pixel = color
        }
    }

    pub fn blend_pixel(&mut self, p: IVec2, color: Color, alpha: u8) {
        if let Some(pixel) = self.pixel_mut(p) {
            *pixel = pixel.blend(color, alpha);
        }
    }

    pub fn draw_range(&mut self, a: IVec2, b: IVec2, color: Color, alpha: u8) {
        debug_assert_eq!(a.y, b.y, "draw_range expects a horizontal span");

        let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));

        for x in x0.max(0)..=x1.min(self.width as i32 - 1) {
            self.draw_pixel(IVec2::new(x, a.y), color, alpha);
        }
    }
}
