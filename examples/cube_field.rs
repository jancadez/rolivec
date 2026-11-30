//! Many spinning cubes, each drawn with its own `render_mesh` call.
//!
//! The camera circles the field on its own, moving in and out. Using the free
//! camera controls (WASD, Space, left Shift and the captured mouse) takes over,
//! and R gives control back. The up and down arrows double or halve the number
//! of cubes, P pauses the animation and M toggles wireframe.
//!
//! Q quits.

use rolivec::camera::Camera;
use rolivec::color::Color;
use rolivec::framebuffer::{Framebuffer, RenderingMode};
use rolivec::math::{Mat4, Vec3, Vec4};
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

const DEFAULT_COUNT: usize = 1000;
const MIN_COUNT: usize = 125;

/// The cubes are placed in a grid with this many cells along each axis.
const GRID: usize = 20;
const MAX_COUNT: usize = GRID * GRID * GRID;
const SPACING: f32 = 3.0;
const SEED: u64 = 0x5eed;

struct Cube {
    pos: Vec3,
    /// Half the length of an edge.
    size: f32,
    /// Starting rotation and speed around the y and z axes.
    angle: (f32, f32),
    speed: (f32, f32),
    tint: Vec3,
}

struct CubeShader {
    mvp: Mvp,
    size: f32,
    tint: Vec3,
}

impl Shader for CubeShader {
    type Vertex = Vec3;
    type Varying = Vec3;

    fn vertex(&self, v: &Self::Vertex) -> (Vec4, Self::Varying) {
        // Mixing in the corner's position keeps the faces distinguishable.
        let corner = (*v + Vec3::one()) * 0.5;
        let color = self.tint * 0.65 + corner * 0.35;

        (self.mvp.clip(&(*v * self.size)), color)
    }

    fn fragment(&self, v: Self::Varying, _frag: Fragment) -> Option<Color> {
        Some(Color::vec3(v))
    }
}

/// Random cubes, each in its own grid cell. The cells are in random order, so
/// any number of cubes from the start of the list is spread over the field.
fn cubes() -> Vec<Cube> {
    let mut random = Random::new(SEED);
    let mut cells: Vec<usize> = (0..MAX_COUNT).collect();
    random.shuffle(&mut cells);

    let middle = (GRID - 1) as f32 * 0.5;

    cells
        .into_iter()
        .map(|cell| {
            let mut axis =
                |index: usize| (index as f32 - middle) * SPACING + random.range(-0.6, 0.6);
            let pos = Vec3::new(
                axis(cell % GRID),
                axis(cell / GRID % GRID),
                axis(cell / (GRID * GRID)),
            );

            Cube {
                pos,
                size: random.range(0.25, 0.7),
                angle: (random.range(0.0, 6.3), random.range(0.0, 6.3)),
                speed: (random.range(-2.0, 2.0), random.range(-2.0, 2.0)),
                tint: Vec3::new(
                    random.range(0.1, 1.0),
                    random.range(0.1, 1.0),
                    random.range(0.1, 1.0),
                ),
            }
        })
        .collect()
}

/// Puts the camera on a circle around the middle of the field, looking inward.
/// The radius changes so that the path goes both through and around the cubes.
fn orbit(camera: &mut Camera, time: f32) {
    let angle = time * 0.25;
    let radius = 40.0 + 28.0 * (time * 0.4).cos();
    let height = 8.0;

    camera.set_pos(Vec3::new(
        radius * angle.sin(),
        height,
        radius * angle.cos(),
    ));
    camera.set_yaw(-angle);
    camera.set_pitch((height / radius).atan());
}

fn main() {
    let mesh = cube();
    let cubes = cubes();
    let mut count = DEFAULT_COUNT;

    let mut camera = Camera::new(
        Vec3::zero(),
        0.0,
        0.0,
        60_f32.to_radians(),
        WIDTH,
        HEIGHT,
        0.1,
        200.0,
    );
    orbit(&mut camera, 0.0);

    let mut automatic = true;
    let mut paused = false;
    let mut time = 0.0;
    let mut orbit_time = 0.0;

    println!("cubes: {count}");

    let sdl_context = sdl3::init().unwrap();
    let video_subsystem = sdl_context.video().unwrap();

    let window = video_subsystem
        .window("rolivec: cube_field", WIDTH as u32, HEIGHT as u32)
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
        let previous = count;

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
                    Keycode::Up => count = (count * 2).min(MAX_COUNT),
                    Keycode::Down => count = (count / 2).max(MIN_COUNT),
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

        if count != previous {
            println!("cubes: {count}");
        }

        let movement = movement(&event_pump.keyboard_state());
        // Using the camera controls takes over from the automatic camera.
        automatic &= movement == Vec3::zero() && motion == (0.0, 0.0);

        if !paused {
            time += dt;
        }

        if automatic {
            if !paused {
                orbit_time += dt;
            }
            orbit(&mut camera, orbit_time);
        } else {
            fly(&mut camera, movement, motion, 15.0 * dt);
        }

        fb.clear_all(Color::BLACK);

        let view_proj = camera.view_proj();
        for cube in &cubes[..count] {
            let model = Mat4::translate(cube.pos.x, cube.pos.y, cube.pos.z)
                * Mat4::rot_y(cube.angle.0 + cube.speed.0 * time)
                * Mat4::rot_z(cube.angle.1 + cube.speed.1 * time);
            let shader = CubeShader {
                mvp: Mvp::new(model, view_proj),
                size: cube.size,
                tint: cube.tint,
            };

            fb.render_mesh(&mesh, &shader);
        }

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

/// A cube from -1 to 1 on every axis, with outward faces that survive the
/// default backface culling.
fn cube() -> Mesh<Vec3> {
    Mesh::new(
        vec![
            Vec3::new(-1.0, 1.0, 1.0),
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(-1.0, -1.0, 1.0),
            Vec3::new(1.0, -1.0, 1.0),
            Vec3::new(-1.0, 1.0, -1.0),
            Vec3::new(1.0, 1.0, -1.0),
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(1.0, -1.0, -1.0),
        ],
        vec![
            [0, 2, 1],
            [1, 2, 3],
            [5, 6, 4],
            [7, 6, 5],
            [0, 1, 5],
            [0, 5, 4],
            [1, 3, 7],
            [1, 7, 5],
            [3, 2, 6],
            [7, 3, 6],
            [4, 6, 2],
            [0, 4, 2],
        ],
    )
    .unwrap()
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
