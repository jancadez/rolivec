//! Mandelbrot and Julia sets drawn by a fragment shader on two triangles that
//! cover the screen. Almost all the time is spent in `fragment`, and its cost
//! differs a lot between parts of the screen.
//!
//! It starts with an automatic zoom. WASD or the captured mouse pans, and Space
//! and left Shift zoom in and out. Moving or zooming stops the automatic zoom,
//! and R restarts it. J switches between the sets, P pauses the animation, and
//! the up and down arrows double or halve the iteration limit. Clicking the
//! window captures the mouse and Escape releases it.
//!
//! Q quits.

use rolivec::color::Color;
use rolivec::framebuffer::Framebuffer;
use rolivec::math::{Vec2, Vec3, Vec4};
use rolivec::mesh::Mesh;
use rolivec::shade::{Fragment, Shader};
use sdl3::event::Event;
use sdl3::keyboard::{KeyboardState, Keycode, Scancode};
use sdl3::pixels::PixelFormat;
use std::time::{Duration, Instant};

const WIDTH: usize = 1600;
const HEIGHT: usize = 900;
/// How often the frame rate is printed.
const REPORT_INTERVAL: Duration = Duration::from_millis(500);

const ITERATIONS: u32 = 256;
const MIN_ITERATIONS: u32 = 32;
const MAX_ITERATIONS: u32 = 4096;

/// Half of the visible height in the complex plane.
const START_HALF_HEIGHT: f32 = 1.25;
const MAX_HALF_HEIGHT: f32 = 2.5;
/// Zooming in further makes neighboring pixels round to the same `f32`.
const MIN_HALF_HEIGHT: f32 = 1e-4;

const MANDELBROT_CENTER: Vec2 = Vec2::new(-0.6, 0.0);
/// A detailed spot on the edge of the Mandelbrot set.
const TOUR_TARGET: Vec2 = Vec2::new(-0.743_644, 0.131_826);
/// Seconds to zoom all the way in and back out.
const TOUR_PERIOD: f32 = 20.0;

/// Pan speed in half heights per second.
const PAN_SPEED: f32 = 1.0;
/// Each second of zooming changes the scale by a factor of e to this power.
const ZOOM_SPEED: f32 = 1.2;

struct FractalShader {
    center: Vec2,
    half_height: f32,
    /// The constant of the Julia set, or `None` for the Mandelbrot set.
    julia: Option<Vec2>,
    iterations: u32,
}

impl Shader for FractalShader {
    /// A position in normalized device coordinates.
    type Vertex = Vec2;
    /// A point in the complex plane, with the real part in x.
    type Varying = Vec2;

    fn vertex(&self, v: &Self::Vertex) -> (Vec4, Self::Varying) {
        let aspect = WIDTH as f32 / HEIGHT as f32;
        let offset = Vec2::new(v.x * aspect, v.y) * self.half_height;

        (Vec4::new(v.x, v.y, 0.0, 1.0), self.center + offset)
    }

    fn fragment(&self, point: Self::Varying, _frag: Fragment) -> Option<Color> {
        let (mut z, c) = match self.julia {
            Some(c) => (point, c),
            None => (Vec2::zero(), point),
        };

        for i in 0..self.iterations {
            z = Vec2::new(z.x * z.x - z.y * z.y, 2.0 * z.x * z.y) + c;
            let length_squared = z.dot(z);

            // A larger limit than the usual 4 gives smoother color bands.
            if length_squared > 256.0 {
                let smooth = i as f32 + 1.0 - (0.5 * length_squared.log2()).log2();
                return Some(palette(smooth.max(0.0)));
            }
        }

        Some(Color::BLACK)
    }
}

fn palette(n: f32) -> Color {
    let t = n.sqrt() * 0.25;
    let wave = |phase: f32| 0.5 - 0.5 * (std::f32::consts::TAU * (t + phase)).cos();

    Color::vec3(Vec3::new(wave(0.0), wave(0.9), wave(0.8)))
}

struct View {
    center: Vec2,
    half_height: f32,
    /// Time since the automatic zoom started, or `None` if the user took over.
    tour: Option<f32>,
}

impl View {
    fn mandelbrot_tour() -> View {
        View {
            center: MANDELBROT_CENTER,
            half_height: START_HALF_HEIGHT,
            tour: Some(0.0),
        }
    }

    fn julia() -> View {
        View {
            center: Vec2::zero(),
            half_height: START_HALF_HEIGHT,
            tour: None,
        }
    }

    /// `movement` pans with x and y and zooms with z.
    fn update(&mut self, movement: Vec3, motion: (f32, f32), dt: f32, paused: bool) {
        let keys = Vec2::new(movement.x, movement.y);
        let zoom = movement.z;
        let (dx, dy) = motion;

        // Dragging moves the picture along with the mouse.
        let units_per_pixel = 2.0 * self.half_height / HEIGHT as f32;
        let pan = keys * (PAN_SPEED * self.half_height * dt) + Vec2::new(-dx, dy) * units_per_pixel;

        if pan != Vec2::zero() || zoom != 0.0 {
            self.tour = None;
            self.center += pan;
            self.half_height = (self.half_height * (-zoom * ZOOM_SPEED * dt).exp())
                .clamp(MIN_HALF_HEIGHT, MAX_HALF_HEIGHT);
        } else if let Some(time) = &mut self.tour
            && !paused
        {
            *time += dt;

            // Goes from 0 to 1 and back, slowing down at both ends.
            let depth = 0.5 - 0.5 * (std::f32::consts::TAU * *time / TOUR_PERIOD).cos();
            self.half_height =
                START_HALF_HEIGHT * (MIN_HALF_HEIGHT / START_HALF_HEIGHT).powf(depth);

            // Keeps the target at a steady place on screen while zooming.
            let remaining =
                (self.half_height - MIN_HALF_HEIGHT) / (START_HALF_HEIGHT - MIN_HALF_HEIGHT);
            self.center = TOUR_TARGET + (MANDELBROT_CENTER - TOUR_TARGET) * remaining;
        }
    }
}

/// The keys being held: A and D in x, S and W in y, and left Shift and Space in
/// z.
fn movement(keys: &KeyboardState) -> Vec3 {
    let axis = |positive, negative| {
        keys.is_scancode_pressed(positive) as i32 as f32
            - keys.is_scancode_pressed(negative) as i32 as f32
    };

    Vec3::new(
        axis(Scancode::D, Scancode::A),
        axis(Scancode::W, Scancode::S),
        axis(Scancode::Space, Scancode::LShift),
    )
}

fn main() {
    // Counterclockwise, so backface culling keeps both triangles.
    let screen = Mesh::new(
        vec![
            Vec2::new(-1.0, -1.0),
            Vec2::new(1.0, -1.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(-1.0, 1.0),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    )
    .unwrap();

    let mut view = View::mandelbrot_tour();
    let mut julia = false;
    let mut julia_angle = 2.4_f32;
    let mut iterations = ITERATIONS;
    let mut paused = false;

    let sdl_context = sdl3::init().unwrap();
    let video_subsystem = sdl_context.video().unwrap();

    let window = video_subsystem
        .window("rolivec: fractal", WIDTH as u32, HEIGHT as u32)
        .position_centered()
        .build()
        .unwrap();

    let mut canvas = window.into_canvas();
    let mut event_pump = sdl_context.event_pump().unwrap();
    let mouse = sdl_context.mouse();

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
        let mut motion = (0.0, 0.0);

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
                    Keycode::Escape => mouse.set_relative_mouse_mode(canvas.window(), false),
                    Keycode::J | Keycode::R => {
                        julia ^= key == Keycode::J;
                        view = if julia {
                            View::julia()
                        } else {
                            View::mandelbrot_tour()
                        };
                    }
                    Keycode::Up => {
                        iterations = (iterations * 2).min(MAX_ITERATIONS);
                        println!("iterations: {iterations}");
                    }
                    Keycode::Down => {
                        iterations = (iterations / 2).max(MIN_ITERATIONS);
                        println!("iterations: {iterations}");
                    }
                    Keycode::P => paused = !paused,
                    _ => {}
                },
                Event::MouseButtonDown { .. } => {
                    mouse.set_relative_mouse_mode(canvas.window(), true)
                }
                Event::MouseMotion { xrel, yrel, .. }
                    if mouse.relative_mouse_mode(canvas.window()) =>
                {
                    motion.0 += xrel;
                    motion.1 += yrel;
                }
                _ => {}
            }
        }

        let movement = movement(&event_pump.keyboard_state());

        view.update(movement, motion, dt, paused);

        if julia && !paused {
            julia_angle += 0.2 * dt;
        }

        let shader = FractalShader {
            center: view.center,
            half_height: view.half_height,
            julia: julia.then(|| Vec2::new(julia_angle.cos(), julia_angle.sin()) * 0.7885),
            iterations,
        };

        fb.clear_all(Color::BLACK);
        fb.render_mesh(&screen, &shader);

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
