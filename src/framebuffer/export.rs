use crate::color::Color;
use crate::framebuffer::Framebuffer;

impl Framebuffer {
    pub fn rgbx32_into(&self, buf: &mut [u8], pitch: usize) {
        let t = Framebuffer::TILE_SIZE;
        let color_sz = size_of::<Color>();
        let mut tstart: usize = 0;
        let mut dst_idx: usize = 0;

        for ty in 0..self.tile_y {
            let height = (self.height - ty * t).min(t);

            for tx in 0..self.tile_x {
                let width = (self.width - tx * t).min(t);

                for tr in 0..t.min(height) {
                    let src_start = tstart + tr * t;
                    let src_slice = &self.pixels[src_start..src_start + width];

                    let dst_start = dst_idx + t * tx * color_sz + tr * pitch;
                    let dst_slice = &mut buf[dst_start..dst_start + width * color_sz];

                    let src_bytes = unsafe {
                        std::slice::from_raw_parts(src_slice.as_ptr() as *const u8, width * color_sz)
                    };

                    dst_slice.copy_from_slice(src_bytes);
                }

                tstart += t * t;
            }
            
            dst_idx += t * pitch;
        }
    }
}
