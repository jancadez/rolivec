use rolivec::color::Color;
use rolivec::framebuffer::Framebuffer;
use rolivec::math::{Mat4, Vec2, Vec3};
use rolivec::shade::BarycentricShader;
use std::io::Result;
use std::sync::atomic::{AtomicUsize, Ordering};

mod ppm;

fn main() -> Result<()> {
    ppm::reset()?;

    let mut fb = Framebuffer::new(800, 600);

    fb.clear(Color::BLUE);
    write(&fb)?;

    fb.line(Vec2::new(-1.0, -1.0), Vec2::new(1.0, 1.0), Color::ORANGE, 255);
    write(&fb)?;

    fb.rectangle(Vec2::new(-1.0, -1.0), Vec2::new(-0.5, -0.5), Color::LIME, 255);
    write(&fb)?;

    fb.rectangle(Vec2::new(-0.25, -0.25), Vec2::new(-0.75, -0.75), Color::LAVENDER, 100);
    write(&fb)?;

    let shader = BarycentricShader::new(Mat4::identity(), Mat4::identity());

    fb.draw_triangle(
        [
            Vec3::new(-1.0, -1.0, 1.0),
            Vec3::new(1.0, -1.0, 1.0),
            Vec3::new(0.0, 1.0, 1.0),
        ],
        &shader,
    );
    write(&fb)?;

    Ok(())
}

fn write(fb: &Framebuffer) -> Result<()> {
    ppm::write(fb, &format!("frame{:03}.ppm", next_frame()))
}

fn next_frame() -> usize {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    COUNTER.fetch_add(1, Ordering::Relaxed) + 1
}
