//! Large triangles stacked in depth, which can be drawn front to back, back to
//! front or in a random order. Front to back lets the depth test skip the most
//! shading.
//!
//! This also helps to find bugs in the order of drawing:
//! - The layers have different depths, so every order must give the same image.
//! - The fan in the lower left is made of overlapping triangles at exactly the
//!   same depth. Each one must cover the ones drawn before it.
//! - The two triangles in the lower right pass through each other, which must
//!   give a straight, steady line where they meet.
//!
//! O changes the order, the up and down arrows double or halve the number of
//! layers, P pauses the animation and M toggles wireframe.
//!
//! When the order or number of layers changes, one frame counts the calls to
//! the fragment shader.
//!
//! Q quits.

use rolivec::color::Color;
use rolivec::framebuffer::{Framebuffer, RenderingMode};
use rolivec::math::{Vec3, Vec4};
use rolivec::shade::{Fragment, Shader};
use sdl3::event::Event;
use sdl3::keyboard::Keycode;
use sdl3::pixels::PixelFormat;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const WIDTH: usize = 1600;
const HEIGHT: usize = 900;
/// How often the frame rate is printed.
const REPORT_INTERVAL: Duration = Duration::from_millis(500);

const DEFAULT_LAYERS: usize = 16;
const MAX_LAYERS: usize = 256;
const SEED: u64 = 42;

/// Steps of made-up work in the fragment shader, so that skipping it matters.
const SHADER_WORK: u32 = 4;

#[derive(Clone, Copy, PartialEq)]
enum Order {
    FrontToBack,
    BackToFront,
    Shuffled,
}

impl Order {
    fn next(self) -> Order {
        match self {
            Order::FrontToBack => Order::BackToFront,
            Order::BackToFront => Order::Shuffled,
            Order::Shuffled => Order::FrontToBack,
        }
    }

    fn describe(self) -> &'static str {
        match self {
            Order::FrontToBack => "front to back",
            Order::BackToFront => "back to front",
            Order::Shuffled => "shuffled",
        }
    }
}

/// A position in normalized device coordinates and a color.
type Vertex = (Vec3, Vec3);

struct LayerShader<'a> {
    /// Counts the calls to `fragment`. It's only set for the counting frames,
    /// because updating it for every pixel would affect the timings.
    counter: Option<&'a AtomicU64>,
}

impl Shader for LayerShader<'_> {
    type Vertex = Vertex;
    type Varying = Vec3;

    fn vertex(&self, (pos, color): &Self::Vertex) -> (Vec4, Self::Varying) {
        (Vec4::new(pos.x, pos.y, pos.z, 1.0), *color)
    }

    fn fragment(&self, color: Self::Varying, frag: Fragment) -> Option<Color> {
        if let Some(counter) = self.counter {
            counter.fetch_add(1, Ordering::Relaxed);
        }

        // Faint rings, made by adding up several waves.
        let radius = (frag.pos.x * frag.pos.x + frag.pos.y * frag.pos.y).sqrt();
        let mut wave = 0.0;
        for i in 1..=SHADER_WORK {
            let i = i as f32;
            wave += (radius * 20.0 * i).sin() / i;
        }

        Some(Color::vec3(color * (0.9 + 0.06 * wave)))
    }
}

struct Layer {
    center: (f32, f32),
    /// Distance from the center to the corners.
    radius: f32,
    angle: f32,
    speed: f32,
    depth: f32,
    color: Vec3,
}

/// Layers sorted from front to back. Nearer ones are smaller, so that the ones
/// behind them stay partly visible.
fn layers(count: usize) -> Vec<Layer> {
    let mut random = Random::new(SEED);

    (0..count)
        .map(|i| {
            // From 0 for the front layer to 1 for the back one.
            let t = i as f32 / (count.max(2) - 1) as f32;
            let hue = i as f32 * 0.618;
            let channel = |offset: f32| 0.5 + 0.4 * (TAU * (hue + offset)).cos();

            Layer {
                center: (random.range(-0.25, 0.25), random.range(-0.25, 0.25)),
                radius: 1.0 + 1.6 * t,
                angle: random.range(0.0, TAU),
                speed: random.range(-0.5, 0.5),
                // Depths 0 and below are left for the test shapes.
                depth: 0.2 + 0.7 * t,
                color: Vec3::new(channel(0.0), channel(0.33), channel(0.67)),
            }
        })
        .collect()
}

/// The corners of an equilateral triangle, counterclockwise.
fn corners(layer: &Layer, time: f32) -> [Vertex; 3] {
    let aspect = WIDTH as f32 / HEIGHT as f32;

    [0, 1, 2].map(|corner| {
        let angle = layer.angle + layer.speed * time + corner as f32 * TAU / 3.0;
        let pos = Vec3::new(
            layer.center.0 + layer.radius * angle.cos(),
            // Scaled so that the triangle isn't stretched by the screen.
            layer.center.1 + layer.radius * angle.sin() * aspect / 1.5,
            layer.depth,
        );

        // Each corner has a different brightness.
        (pos, layer.color * (1.0 - 0.25 * corner as f32))
    })
}

/// Overlapping triangles that all have a depth of exactly 0. Interpolating zeros
/// has no rounding error, so their depths are equal in every pixel.
fn draw_fan(fb: &mut Framebuffer, shader: &LayerShader, time: f32) {
    let colors = [
        Color::RED,
        Color::ORANGE,
        Color::YELLOW,
        Color::GREEN,
        Color::BLUE,
        Color::PURPLE,
    ];

    for (i, color) in colors.into_iter().enumerate() {
        let color = Vec3::new(color.r as f32, color.g as f32, color.b as f32) * (1.0 / 255.0);
        let angle = time * 0.4 + i as f32 * 0.5;
        let point = |angle: f32, length: f32| {
            let x = -0.62 + length * angle.cos() * HEIGHT as f32 / WIDTH as f32;
            let y = -0.55 + length * angle.sin();
            (Vec3::new(x, y, 0.0), color)
        };

        fb.draw_triangle(
            [
                point(angle, 0.0),
                point(angle, 0.38),
                point(angle + 1.1, 0.38),
            ],
            shader,
        );
    }
}

/// Two triangles tilted in opposite directions, so that each is in front on one
/// side of the line where they cross.
fn draw_crossing(fb: &mut Framebuffer, shader: &LayerShader, time: f32) {
    let tilt = 0.08;
    let sway = 0.06 * (time * 0.7).sin();
    let vertex = |x: f32, y: f32, z: f32, color: Vec3| (Vec3::new(x, y, z), color);

    let light = Vec3::new(0.95, 0.95, 0.95);
    let dark = Vec3::new(0.12, 0.12, 0.15);

    fb.draw_triangle(
        [
            vertex(0.40, -0.90, -0.1 - tilt, light),
            vertex(0.90, -0.55 + sway, -0.1 + tilt, light),
            vertex(0.40, -0.20, -0.1 - tilt, light),
        ],
        shader,
    );
    fb.draw_triangle(
        [
            vertex(0.90, -0.90, -0.1 - tilt, dark),
            vertex(0.90, -0.20, -0.1 - tilt, dark),
            vertex(0.40, -0.55 - sway, -0.1 + tilt, dark),
        ],
        shader,
    );
}

fn draw_order(order: Order, count: usize) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..count).collect();

    match order {
        Order::FrontToBack => {}
        Order::BackToFront => indices.reverse(),
        Order::Shuffled => Random::new(SEED).shuffle(&mut indices),
    }

    indices
}

fn main() {
    let mut order = Order::BackToFront;
    let mut count = DEFAULT_LAYERS;

    let mut all = layers(count);
    let mut indices = draw_order(order, count);
    let mut report = true;
    let mut paused = false;
    let mut time = 0.0;

    let sdl_context = sdl3::init().unwrap();
    let video_subsystem = sdl_context.video().unwrap();

    let window = video_subsystem
        .window("rolivec: overdraw", WIDTH as u32, HEIGHT as u32)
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
        let previous = (order, count);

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
                    Keycode::O => order = order.next(),
                    Keycode::Up => count = (count * 2).min(MAX_LAYERS),
                    Keycode::Down => count = (count / 2).max(1),
                    Keycode::M => fb.set_mode(match fb.mode() {
                        RenderingMode::Normal => RenderingMode::Wireframe,
                        RenderingMode::Wireframe => RenderingMode::Normal,
                    }),
                    Keycode::P => paused = !paused,
                    _ => {}
                },
                _ => {}
            }
        }

        if previous != (order, count) {
            all = layers(count);
            indices = draw_order(order, count);
            report = true;
        }
        if !paused {
            time += dt;
        }

        let counter = AtomicU64::new(0);
        let shader = LayerShader {
            counter: report.then_some(&counter),
        };

        fb.clear_all(Color::BLACK);
        for &i in &indices {
            fb.draw_triangle(corners(&all[i], time), &shader);
        }

        if report {
            let shaded = counter.load(Ordering::Relaxed);
            println!(
                "{count} layers, {}: {shaded} fragments shaded, {:.2} per screen pixel",
                order.describe(),
                shaded as f64 / (WIDTH * HEIGHT) as f64
            );
            report = false;
        }

        // Drawn after the count, which is only about the layers.
        let plain = LayerShader { counter: None };
        draw_fan(&mut fb, &plain, time);
        draw_crossing(&mut fb, &plain, time);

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

/// A small seeded random number generator (xorshift), so that the scene is the
/// same on every run.
struct Random(u64);

impl Random {
    fn new(seed: u64) -> Random {
        // Xorshift would only ever produce zeros from a zero state.
        Random(seed.max(1))
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number from `min` up to, but not including, `max`.
    fn range(&mut self, min: f32, max: f32) -> f32 {
        // 24 bits fit exactly in an `f32`.
        let unit = (self.next() >> 40) as f32 / (1 << 24) as f32;
        min + (max - min) * unit
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = (self.next() % (i as u64 + 1)) as usize;
            items.swap(i, j);
        }
    }
}
