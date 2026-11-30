use rolivec::color::Color;
use rolivec::framebuffer::Framebuffer;
use rolivec::math::{Mat4, Vec2, Vec3};
use rolivec::shade::BarycentricShader;
use std::fs::{self, File};
use std::io::{BufWriter, Result, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

const OUTPUT_DIR: &str = "output";

fn main() -> Result<()> {
    reset_output()?;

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

/// Writes the framebuffer to the next numbered PPM file.
fn write(fb: &Framebuffer) -> Result<()> {
    let path = Path::new(OUTPUT_DIR).join(format!("frame{:03}.ppm", next_frame()));
    let mut writer = BufWriter::new(File::create(path)?);

    write!(writer, "P6\n{} {}\n255\n", fb.width(), fb.height())?;
    let pitch = fb.width() * 3;
    let mut rgb = vec![0; pitch * fb.height()];
    fb.rgb24_into(&mut rgb, pitch);
    writer.write_all(&rgb)?;

    writer.flush()
}

fn next_frame() -> usize {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    COUNTER.fetch_add(1, Ordering::Relaxed) + 1
}

/// Creates the output directory, or deletes everything in it.
fn reset_output() -> Result<()> {
    fs::create_dir_all(OUTPUT_DIR)?;

    for entry in fs::read_dir(OUTPUT_DIR)? {
        let path = entry?.path();

        if path.is_dir() {
            fs::remove_dir_all(path)?;
        } else {
            fs::remove_file(path)?;
        }
    }

    Ok(())
}
