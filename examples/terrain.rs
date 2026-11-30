//! A flight over a heightmap generated from noise, colored by height and fading
//! into fog. It draws one large mesh of many small triangles.
//!
//! The camera flies in a circle on its own. Using the free camera controls
//! (WASD, Space, left Shift and the captured mouse) takes over, and R gives
//! control back. The up and down arrows double or halve the grid resolution,
//! P pauses the flight and M toggles wireframe.
//!
//! Q quits.

use rolivec::camera::Camera;
use rolivec::color::Color;
use rolivec::framebuffer::{Framebuffer, RenderingMode};
use rolivec::math::{Mat4, Vec2, Vec3, Vec4};
use rolivec::mesh::Mesh;
use rolivec::shade::{Fragment, Mvp, Shader};
use sdl3::event::Event;
use sdl3::keyboard::{KeyboardState, Keycode, Scancode};
use sdl3::pixels::PixelFormat;
use std::time::{Duration, Instant};

const WIDTH: usize = 1600;
const HEIGHT: usize = 900;
/// How often the frame rate is printed.
const REPORT_INTERVAL: Duration = Duration::from_millis(500);

/// Radians per pixel of mouse movement.
const SENSITIVITY: f32 = 0.0015;
const MAX_PITCH: f32 = 88_f32.to_radians();

const DEFAULT_CELLS: usize = 256;
const MIN_CELLS: usize = 32;
const MAX_CELLS: usize = 1024;
const SEED: u64 = 7;

/// Length of each side of the terrain.
const SIZE: f32 = 240.0;
/// Height of the highest possible peak.
const PEAK: f32 = 30.0;
/// Noise values below this are flat water.
const WATER_LEVEL: f32 = 0.4;

const FOG_START: f32 = 35.0;
const FOG_END: f32 = 115.0;
const SKY: Vec3 = Vec3::new(0.62, 0.74, 0.86);

const ORBIT_RADIUS: f32 = 60.0;
/// Radians per second.
const ORBIT_SPEED: f32 = 0.1;

/// Several layers of value noise.
struct Noise {
    /// Random values on a grid that repeats.
    values: Vec<f32>,
}

impl Noise {
    const PERIOD: usize = 256;

    fn new(seed: u64) -> Noise {
        let mut random = Random::new(seed);
        let values = (0..Self::PERIOD * Self::PERIOD)
            .map(|_| random.range(0.0, 1.0))
            .collect();

        Noise { values }
    }

    fn lattice(&self, x: i32, y: i32) -> f32 {
        let wrap = |i: i32| i.rem_euclid(Self::PERIOD as i32) as usize;
        self.values[wrap(x) + wrap(y) * Self::PERIOD]
    }

    /// A single layer, blending smoothly between the grid values.
    fn smooth(&self, p: Vec2) -> f32 {
        let (x, y) = (p.x.floor(), p.y.floor());
        let ease = |t: f32| t * t * (3.0 - 2.0 * t);
        let (tx, ty) = (ease(p.x - x), ease(p.y - y));
        let (x, y) = (x as i32, y as i32);

        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        mix(
            mix(self.lattice(x, y), self.lattice(x + 1, y), tx),
            mix(self.lattice(x, y + 1), self.lattice(x + 1, y + 1), tx),
            ty,
        )
    }

    /// Layers of finer and weaker detail, from 0 to 1.
    fn layered(&self, p: Vec2) -> f32 {
        let mut sum = 0.0;
        let mut weight = 0.5;
        let mut total = 0.0;
        let mut p = p;

        for _ in 0..6 {
            sum += self.smooth(p) * weight;
            total += weight;
            weight *= 0.5;
            // The offset keeps the layers' grids from lining up.
            p = p * 2.0 + Vec2::new(17.3, 9.1);
        }

        sum / total
    }

    /// The height of the ground or water at a point.
    fn height(&self, x: f32, z: f32) -> f32 {
        let n = self.layered(Vec2::new(x, z) * (1.0 / 40.0));
        let land = ((n - WATER_LEVEL) / (0.85 - WATER_LEVEL)).clamp(0.0, 1.0);

        // Raising to a power flattens the valleys and sharpens the peaks.
        land.powf(1.4) * PEAK
    }
}

/// The color of the ground, with fixed sunlight baked in so that the shape of
/// the terrain is visible.
fn ground_color(height: f32, normal: Vec3) -> Vec3 {
    if height <= 0.0 {
        return Vec3::new(0.13, 0.32, 0.55);
    }

    let bands = [
        (0.0, Vec3::new(0.76, 0.70, 0.48)),  // sand
        (1.0, Vec3::new(0.30, 0.55, 0.22)),  // grass
        (7.0, Vec3::new(0.15, 0.38, 0.16)),  // forest
        (13.0, Vec3::new(0.45, 0.39, 0.33)), // rock
        (19.0, Vec3::new(0.95, 0.96, 0.98)), // snow
    ];

    let mut color = bands[0].1;
    for pair in bands.windows(2) {
        let ((low, _), (high, next)) = (pair[0], pair[1]);
        let t = ((height - low) / (high - low)).clamp(0.0, 1.0);
        color = color + (next - color) * t;
    }

    let sun = Vec3::new(-0.5, 0.7, 0.4).normalize();
    color * (0.35 + 0.75 * normal.dot(sun).max(0.0))
}

/// A square grid of `cells` by `cells`, centered on the origin. Each vertex has
/// a position and a color.
fn terrain(noise: &Noise, cells: usize) -> Mesh<(Vec3, Vec3)> {
    let step = SIZE / cells as f32;
    let side = cells + 1;

    let mut vertices = Vec::with_capacity(side * side);
    for row in 0..side {
        for column in 0..side {
            let x = column as f32 * step - SIZE * 0.5;
            let z = row as f32 * step - SIZE * 0.5;
            let height = noise.height(x, z);

            // The slope is sampled at a fixed distance, so that the shading
            // looks similar at every resolution.
            let d = 0.5;
            let normal = Vec3::new(
                noise.height(x - d, z) - noise.height(x + d, z),
                2.0 * d,
                noise.height(x, z - d) - noise.height(x, z + d),
            )
            .normalize();

            vertices.push((Vec3::new(x, height, z), ground_color(height, normal)));
        }
    }

    let mut indices = Vec::with_capacity(cells * cells * 2);
    for row in 0..cells {
        for column in 0..cells {
            let i = row * side + column;
            // Counterclockwise when seen from above.
            indices.push([i, i + side, i + 1]);
            indices.push([i + 1, i + side, i + side + 1]);
        }
    }

    Mesh::new(vertices, indices).unwrap()
}

struct TerrainShader {
    mvp: Mvp,
    eye: Vec3,
}

impl Shader for TerrainShader {
    type Vertex = (Vec3, Vec3);
    /// The ground color in x, y and z, and the amount of fog in w.
    type Varying = Vec4;

    fn vertex(&self, (pos, color): &Self::Vertex) -> (Vec4, Self::Varying) {
        let distance = (*pos - self.eye).length();
        let fog = ((distance - FOG_START) / (FOG_END - FOG_START)).clamp(0.0, 1.0);

        (
            self.mvp.clip(pos),
            Vec4::new(color.x, color.y, color.z, fog),
        )
    }

    fn fragment(&self, v: Self::Varying, _frag: Fragment) -> Option<Color> {
        let ground = Vec3::new(v.x, v.y, v.z);
        Some(Color::vec3(ground + (SKY - ground) * v.w))
    }
}

/// A flight altitude that clears every peak under the circular path.
fn flight_altitude(noise: &Noise) -> f32 {
    let highest = (0..1000)
        .map(|i| {
            let angle = i as f32 / 1000.0 * std::f32::consts::TAU;
            noise.height(ORBIT_RADIUS * angle.sin(), ORBIT_RADIUS * angle.cos())
        })
        .fold(0.0, f32::max);

    highest + 5.0
}

/// Puts the camera on the circular path, facing the direction of flight.
fn orbit(camera: &mut Camera, altitude: f32, time: f32) {
    let angle = time * ORBIT_SPEED;

    camera.set_pos(Vec3::new(
        ORBIT_RADIUS * angle.sin(),
        altitude,
        ORBIT_RADIUS * angle.cos(),
    ));
    camera.set_yaw(std::f32::consts::FRAC_PI_2 - angle);
    camera.set_pitch(0.3);
}

fn describe(cells: usize) {
    println!("grid: {cells} x {cells}, {} triangles", cells * cells * 2);
}

fn main() {
    let noise = Noise::new(SEED);
    let altitude = flight_altitude(&noise);
    let mut cells = DEFAULT_CELLS;
    let mut mesh = terrain(&noise, cells);
    describe(cells);

    let mut camera = Camera::new(
        Vec3::zero(),
        0.0,
        0.0,
        65_f32.to_radians(),
        WIDTH,
        HEIGHT,
        0.2,
        400.0,
    );

    let mut automatic = true;
    let mut paused = false;
    let mut time = 0.0;

    let sdl_context = sdl3::init().unwrap();
    let video_subsystem = sdl_context.video().unwrap();

    let window = video_subsystem
        .window("rolivec: terrain", WIDTH as u32, HEIGHT as u32)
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
        let previous = cells;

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
                    Keycode::Up => cells = (cells * 2).min(MAX_CELLS),
                    Keycode::Down => cells = (cells / 2).max(MIN_CELLS),
                    Keycode::M => fb.set_mode(match fb.mode() {
                        RenderingMode::Normal => RenderingMode::Wireframe,
                        RenderingMode::Wireframe => RenderingMode::Normal,
                    }),
                    Keycode::P => paused = !paused,
                    Keycode::R => automatic = true,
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

        if cells != previous {
            mesh = terrain(&noise, cells);
            describe(cells);
        }

        let movement = movement(&event_pump.keyboard_state());
        // Using the camera controls takes over from the automatic camera.
        automatic &= movement == Vec3::zero() && motion == (0.0, 0.0);

        if automatic {
            orbit(&mut camera, altitude, time);
            if !paused {
                time += dt;
            }
        } else {
            fly(&mut camera, movement, motion, 20.0 * dt);
        }

        // Wireframe lines are white, so they need a dark background.
        let background = match fb.mode() {
            RenderingMode::Normal => Color::vec3(SKY),
            RenderingMode::Wireframe => Color::BLACK,
        };
        fb.clear_all(background);

        let shader = TerrainShader {
            mvp: Mvp::new(Mat4::identity(), camera.view_proj()),
            eye: camera.pos(),
        };
        fb.render_mesh(&mesh, &shader);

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
}

/// The direction the camera is being moved in: right in x, up in y and forward
/// in z.
fn movement(keys: &KeyboardState) -> Vec3 {
    let axis = |positive, negative| {
        keys.is_scancode_pressed(positive) as i32 as f32
            - keys.is_scancode_pressed(negative) as i32 as f32
    };

    let mut v = Vec3::new(
        axis(Scancode::D, Scancode::A),
        0.0,
        axis(Scancode::W, Scancode::S),
    );

    if v.length() != 0.0 {
        v = v.normalize();
    }

    v.y = axis(Scancode::Space, Scancode::LShift);
    v
}

/// Turns the camera by the mouse movement and moves it.
fn fly(camera: &mut Camera, movement: Vec3, motion: (f32, f32), distance: f32) {
    let (dx, dy) = motion;
    camera.set_yaw(camera.yaw() + dx * SENSITIVITY);
    camera.set_pitch((camera.pitch() + dy * SENSITIVITY).clamp(-MAX_PITCH, MAX_PITCH));

    camera.move_right(movement.x * distance);
    camera.move_up(movement.y * distance);
    camera.move_forward(movement.z * distance);
}
