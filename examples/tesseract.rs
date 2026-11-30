//! A rotating 4D hypercube, projected to 3D and then to the screen, drawn only
//! with the 2D functions.
//!
//! Keys 1-6 toggle rotation in the XY, XZ, XW, YZ, YW and ZW planes, P pauses
//! and T toggles trails.
//!
//! Q quits.

use rolivec::color::Color;
use rolivec::framebuffer::Framebuffer;
use rolivec::math::{Mat4, Vec2, Vec3, Vec4};
use sdl3::event::Event;
use sdl3::keyboard::Keycode;
use sdl3::pixels::PixelFormat;
use std::time::{Duration, Instant};

const WIDTH: usize = 1600;
const HEIGHT: usize = 900;
/// How often the frame rate is printed.
const REPORT_INTERVAL: Duration = Duration::from_millis(500);

/// Pairs of axes (x = 0, y = 1, z = 2, w = 3) and their rotation speeds in
/// radians per second.
const PLANES: [(usize, usize, f32); 6] = [
    (0, 1, 0.3),
    (0, 2, 0.5),
    (0, 3, 0.7),
    (1, 2, 0.2),
    (1, 3, 0.4),
    (2, 3, 0.6),
];
const PLANE_KEYS: [Keycode; 6] = [
    Keycode::_1,
    Keycode::_2,
    Keycode::_3,
    Keycode::_4,
    Keycode::_5,
    Keycode::_6,
];

/// Distance of the 4D viewer along the w axis.
const EYE_W: f32 = 3.0;
/// Distance of the 3D viewer along the z axis.
const EYE_Z: f32 = 6.5;
/// Pieces each edge is split into, so its color can change along its length.
const SEGMENTS: usize = 24;

#[derive(Clone, Copy)]
struct Point {
    screen: Vec2,
    /// Position along the 4D viewing axis, from 0 (far) to 1 (near).
    near_w: f32,
    z: f32,
}

fn main() {
    let mut angles = [0.0_f32; 6];
    let mut enabled = [false, true, true, false, true, false];
    let mut paused = false;
    let mut trails = true;
    let mut first_frame = true;

    let aspect = WIDTH as f32 / HEIGHT as f32;
    let view_proj = Mat4::projection(50_f32.to_radians(), aspect, 0.1, 100.0)
        * Mat4::translate(0.0, 0.0, -EYE_Z)
        * Mat4::rot_x(0.35);

    let sdl_context = sdl3::init().unwrap();
    let video_subsystem = sdl_context.video().unwrap();

    let window = video_subsystem
        .window("rolivec: tesseract", WIDTH as u32, HEIGHT as u32)
        .position_centered()
        .build()
        .unwrap();

    let mut canvas = window.into_canvas();
    let mut event_pump = sdl_context.event_pump().unwrap();

    let texture_creator = canvas.texture_creator();
    let mut texture = texture_creator
        .create_texture_streaming(PixelFormat::RGBX32, WIDTH as u32, HEIGHT as u32)
        .unwrap();

    let mut fb = Framebuffer::new(WIDTH, HEIGHT);
    let mut dt = 0.0;
    let mut frame_count = 0;
    let mut last_report = Instant::now();

    'running: loop {
        let frame_start = Instant::now();

        for event in event_pump.poll_iter() {
            match event {
                Event::Quit { .. }
                | Event::KeyDown {
                    keycode: Some(Keycode::Q),
                    ..
                } => break 'running,
                Event::KeyDown {
                    keycode: Some(key),
                    repeat: false,
                    ..
                } => match key {
                    Keycode::P => paused = !paused,
                    Keycode::T => trails = !trails,
                    key if PLANE_KEYS.contains(&key) => {
                        let plane = PLANE_KEYS.iter().position(|&k| k == key).unwrap();
                        enabled[plane] = !enabled[plane];
                    }
                    _ => {}
                },
                _ => {}
            }
        }

        if !paused {
            for i in 0..PLANES.len() {
                if enabled[i] {
                    angles[i] += PLANES[i].2 * dt;
                }
            }
        }

        if trails && !first_frame {
            // Fade the previous frame instead of erasing it.
            let corner = Vec2::new(1.0, 1.0);
            fb.rectangle(-corner, corner, Color::BLACK, 60);
        } else {
            fb.clear(Color::BLACK);
        }
        first_frame = false;

        draw(&mut fb, &angles, view_proj);

        texture
            .with_lock(None, |buf: &mut [u8], pitch: usize| {
                fb.rgbx32_into(buf, pitch);
            })
            .unwrap();

        canvas.clear();
        canvas.copy(&texture, None, None).unwrap();
        canvas.present();

        frame_count += 1;
        let elapsed = last_report.elapsed();
        if elapsed >= REPORT_INTERVAL {
            println!("{:.1} fps", frame_count as f32 / elapsed.as_secs_f32());
            frame_count = 0;
            last_report = Instant::now();
        }

        dt = frame_start.elapsed().as_secs_f32();
    }
}

fn draw(fb: &mut Framebuffer, angles: &[f32; 6], view_proj: Mat4) {
    // Bit n of a vertex index gives the sign of its coordinate on axis n.
    let vertices: [Vec4; 16] = std::array::from_fn(|i| {
        let side = |axis: usize| if i & (1 << axis) == 0 { -1.0 } else { 1.0 };
        rotate(Vec4::new(side(0), side(1), side(2), side(3)), angles)
    });

    // Two vertices share an edge if their indices differ in exactly one bit.
    let mut segments = Vec::with_capacity(32 * SEGMENTS);
    for a in 0..vertices.len() {
        for axis in 0..4 {
            let b = a | (1 << axis);
            if a == b {
                continue;
            }

            let at = |step: usize| {
                let t = step as f32 / SEGMENTS as f32;
                project(vertices[a] + (vertices[b] - vertices[a]) * t, view_proj)
            };
            segments.extend((0..SEGMENTS).map(|s| (at(s), at(s + 1))));
        }
    }

    // There is no depth test for lines, so draw the farthest ones first.
    segments.sort_by(|a, b| (a.0.z + a.1.z).total_cmp(&(b.0.z + b.1.z)).reverse());

    for (a, b) in segments {
        let near = (a.near_w + b.near_w) * 0.5;
        fb.line(a.screen, b.screen, color(near), 255);
    }

    for v in vertices {
        let p = project(v, view_proj);
        let half = 2.0 + 4.0 * p.near_w;
        let size = Vec2::new(half * 2.0 / WIDTH as f32, half * 2.0 / HEIGHT as f32);
        fb.rectangle(p.screen - size, p.screen + size, color(p.near_w), 255);
    }
}

fn rotate(v: Vec4, angles: &[f32; 6]) -> Vec4 {
    let mut v = v.to_array();

    for (&(i, j, _), angle) in PLANES.iter().zip(angles) {
        let (sin, cos) = angle.sin_cos();
        (v[i], v[j]) = (v[i] * cos - v[j] * sin, v[i] * sin + v[j] * cos);
    }

    Vec4::from_array(v)
}

fn project(v: Vec4, view_proj: Mat4) -> Point {
    // 4D perspective: points with a larger w are closer and appear bigger.
    let scale = EYE_W / (EYE_W - v.w);
    let p = Vec3::new(v.x, v.y, v.z) * scale;
    let clip = view_proj * Vec4::new(p.x, p.y, p.z, 1.0);
    let ndc = clip.project();

    Point {
        screen: Vec2::new(ndc.x, ndc.y),
        // A rotated vertex is at most 2 units from the origin.
        near_w: ((v.w + 2.0) / 4.0).clamp(0.0, 1.0),
        z: ndc.z,
    }
}

fn color(near: f32) -> Color {
    let far = Vec3::new(0.25, 0.2, 0.75);
    let close = Vec3::new(0.3, 1.0, 0.9);
    // Stretch the middle of the range, where most points are.
    let t = ((near - 0.5) * 1.8 + 0.5).clamp(0.0, 1.0);
    Color::vec3(far + (close - far) * t)
}
