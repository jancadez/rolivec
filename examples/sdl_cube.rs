//! A spinning cube above a floor, with a free camera.
//!
//! WASD, Space and left Shift move, and the mouse looks around after clicking
//! the window. Escape releases the mouse and M toggles wireframe.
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

fn main() {
    let cube = cube();
    let floor = floor();

    let mut camera = Camera::new(
        Vec3::new(0.0, 0.0, 4.0),
        0.0,
        0.0,
        60_f32.to_radians(),
        WIDTH,
        HEIGHT,
        0.1,
        100.0,
    );

    let mut cube_shader = CubeShader::new(Mat4::identity(), camera.view_proj());
    let mut floor_shader = FloorShader::new(Mat4::identity(), camera.view_proj());

    const D_RAD: f32 = std::f32::consts::PI / 2.0;
    let mut deg = 0.0;

    let sdl_context = sdl3::init().unwrap();
    let video_subsystem = sdl_context.video().unwrap();

    let window = video_subsystem
        .window("rolivec: sdl_cube", WIDTH as u32, HEIGHT as u32)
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
                    Keycode::M => fb.set_mode(match fb.mode() {
                        RenderingMode::Normal => RenderingMode::Wireframe,
                        RenderingMode::Wireframe => RenderingMode::Normal,
                    }),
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

        fly(&mut camera, movement, motion, 5.0 * dt);
        deg += dt * D_RAD;

        fb.clear_all(Color::BLACK);

        cube_shader.mvp.set_view_proj(camera.view_proj());
        cube_shader
            .mvp
            .set_model(Mat4::rot_y(deg) * Mat4::rot_z(deg));
        fb.render_mesh(&cube, &cube_shader);

        floor_shader.mvp.set_view_proj(camera.view_proj());
        fb.render_mesh(&floor, &floor_shader);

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

fn floor() -> Mesh<(Vec3, Vec3)> {
    Mesh::new(
        vec![
            (Vec3::new(10.0, -2.0, 10.0), Vec3::new(1.0, 1.0, 0.0)),
            (Vec3::new(10.0, -2.0, -10.0), Vec3::new(0.0, 1.0, 0.0)),
            (Vec3::new(-10.0, -2.0, 10.0), Vec3::new(0.0, 1.0, 1.0)),
            (Vec3::new(-10.0, -2.0, -10.0), Vec3::new(1.0, 0.0, 1.0)),
        ],
        vec![[0, 1, 2], [3, 2, 1]],
    )
    .unwrap()
}

pub struct FloorShader {
    pub mvp: Mvp,
}

impl FloorShader {
    pub fn new(model: Mat4, view_proj: Mat4) -> Self {
        Self {
            mvp: Mvp::new(model, view_proj),
        }
    }
}

impl Shader for FloorShader {
    type Vertex = (Vec3, Vec3);
    type Varying = Vec3;

    fn vertex(&self, v: &Self::Vertex) -> (Vec4, Self::Varying) {
        (self.mvp.clip(&v.0), v.1)
    }

    fn fragment(&self, v: Self::Varying, _frag: Fragment) -> Option<Color> {
        Some(Color::vec3(v))
    }
}

pub struct CubeShader {
    pub mvp: Mvp,
}

impl CubeShader {
    pub fn new(model: Mat4, view_proj: Mat4) -> Self {
        Self {
            mvp: Mvp::new(model, view_proj),
        }
    }
}

impl Shader for CubeShader {
    type Vertex = Vec3;
    type Varying = Vec3;

    fn vertex(&self, v: &Self::Vertex) -> (Vec4, Self::Varying) {
        let x = (v.x + 1.0) / 2.0;
        let y = (v.y + 1.0) / 2.0;
        let z = (v.z + 1.0) / 2.0;
        (self.mvp.clip(v), Vec3::new(x, y, z))
    }

    fn fragment(&self, v: Self::Varying, _frag: Fragment) -> Option<Color> {
        Some(Color::vec3(v))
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
