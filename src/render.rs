//! ## The coordinate system:
//! ```
//! | Y    Z
//! |    /
//! |  /
//! |/______X
//! ```

use crate::{
    client::{Clock, Update, WindowResize},
    core::{Commands, Game, GameModule, Res},
    input::Input,
};
use glam::*;
use log::warn;
use std::sync::Arc;
use winit::{keyboard::KeyCode::ShiftLeft, window::Window};

pub struct RenderModule {
    pub window: Window,
}

impl GameModule for RenderModule {
    fn setup(self, game: &mut Game) {
        game.add_resource(Render::init(self.window))
            .add_resource(GlobalCamera::default())
            .add_system(0, free_camera)
            .add_system(0, on_window_resize);
    }
}

struct Frame {
    surface_texture: wgpu::SurfaceTexture,
    encoder: wgpu::CommandEncoder,
    pass: wgpu::RenderPass<'static>,
}

pub struct Render {
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    frame: Option<Frame>,
}

impl Render {
    pub fn init(window: Window) -> Self {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(window)
            .expect("Failed to create surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::None,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            apply_limit_buckets: false,
        }))
        .expect("Failed to create adapter");

        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .expect("Failed to create device");

        let surface_config = surface
            .get_default_config(&adapter, size.width, size.height)
            .expect("Failed to get surface configuration");

        surface.configure(&device, &surface_config);

        Self {
            surface,
            device,
            queue,
            surface_config,
            frame: None,
        }
    }

    /// returns false if frame skipped
    fn begin_frame(&mut self) -> bool {
        use wgpu::CurrentSurfaceTexture::*;
        let surface_texture = match self.surface.get_current_texture() {
            Success(texture) | Suboptimal(texture) => texture,
            Outdated => {
                self.surface.configure(&self.device, &self.surface_config);
                return false;
            }
            Timeout => {
                return false;
            }
            Occluded => {
                return false;
            }
            Validation => {
                return false;
            }
            Lost => panic!("device LOST!"),
        };

        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::GREEN),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            .forget_lifetime();

        self.frame = Some(Frame {
            surface_texture,
            encoder,
            pass,
        });

        true
    }

    fn end_frame(&mut self) {
        let Some(frame) = self.frame.take() else {
            return;
        };

        let Frame {
            surface_texture,
            encoder,
            pass,
        } = frame;

        drop(pass);

        let buffer = encoder.finish();
        self.queue.submit([buffer]);
        self.queue.present(surface_texture);
    }

    fn resize(&mut self, size: UVec2) {
        if size.x == 0 || size.y == 0 {
            warn!("surface can't have zero width or height");
            return;
        }
        self.surface_config.width = size.x;
        self.surface_config.height = size.y;
        self.surface.configure(&self.device, &self.surface_config);
    }
}

pub struct Draw;

pub fn do_draw(mut cmd: Commands, mut render: Res<Render>) {
    if render.begin_frame() {
        cmd.event(Draw);
        cmd.command(|mut render: Res<Render>| render.end_frame());
    }
}

fn on_window_resize(WindowResize(size): &WindowResize, mut render: Res<Render>) {
    render.resize(*size)
}

/// All angles uses radians.
/// Rotation is clockwise, axis applied in order: Y, X,
/// Z is camera tilt.
#[derive(Copy, Clone)]
pub struct Camera {
    pub pos: Vec3,
    pub zoom: f32,
    pub fov: f32,
    pub rotation: Vec3,
}

impl Camera {
    fn matrix(&self, ratio: f32) -> Mat4 {
        let dir = self.rotation() * Vec3::Z;
        let up = Quat::from_rotation_z(-self.rotation.z) * -Vec3::Y;

        Mat4::perspective_lh(self.fov, ratio, 0., 100.)
            * Mat4::look_to_lh(self.pos, dir, up)
            * Mat4::from_scale(Vec3::splat(self.zoom))
    }

    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_y(-self.rotation.y) * Quat::from_rotation_x(-self.rotation.x)
    }
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            pos: Vec3::ZERO,
            zoom: 1.0,
            fov: 30.0,
            rotation: Vec3::ZERO,
        }
    }
}

#[derive(Default)]
pub struct GlobalCamera {
    camera: Camera,
    matrix: Mat4,
    ratio: f32,
}

impl GlobalCamera {
    pub fn get(&self) -> &Camera {
        &self.camera
    }

    pub fn set(&mut self, camera: Camera) {
        self.camera = camera;
        self.matrix = self.camera.matrix(self.ratio);
    }
}

fn free_camera(_: &Update, mut global: Res<GlobalCamera>, clock: Res<Clock>, input: Res<Input>) {
    use crate::input::KeyCode::*;

    const SPEED: f32 = 6.;
    const DELTA_TO_RAD: f32 = 0.4;
    const RAD: f32 = std::f32::consts::PI / 180.;

    let dt = clock.delta_time();
    let mut camera = global.camera;

    let mut move_vec = Vec3::ZERO;
    if input.is_key_down(KeyW) {
        move_vec += Vec3::Z
    }
    if input.is_key_down(KeyS) {
        move_vec -= Vec3::Z
    }
    if input.is_key_down(KeyA) {
        move_vec -= Vec3::X
    }
    if input.is_key_down(KeyD) {
        move_vec += Vec3::X
    }

    if move_vec != Vec3::ZERO {
        camera.pos += camera.rotation() * move_vec.normalize() * SPEED * dt;
    }

    let mut y_move = 0.;
    if input.is_key_down(ShiftLeft) {
        y_move -= 1.
    }
    if input.is_key_down(Space) {
        y_move += 1.
    }
    camera.pos.y += y_move * SPEED * dt;

    let mouse_delta = input.mouse_delta_pos();
    camera.rotation.y += mouse_delta.x * DELTA_TO_RAD;
    camera.rotation.x += mouse_delta.y * DELTA_TO_RAD;
    camera.rotation.x = camera.rotation.x.clamp(-85. * RAD, 85. * RAD);

    global.set(camera);
}
