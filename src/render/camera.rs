use crate::{
    client::{Clock, Update, WindowResize},
    core::Res,
    input::Input,
};
use glam::{Mat4, Quat, Vec2, Vec3, vec2, vec3};
use std::mem;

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
        let dir = self.rotation_quat() * Vec3::Z;
        Mat4::perspective_lh(self.fov, ratio, 0.1, 100.) * Mat4::look_to_lh(self.pos, dir, Vec3::Y)
    }

    pub fn rotation_quat(&self) -> Quat {
        Quat::from_rotation_y(self.rotation.y) * Quat::from_rotation_x(self.rotation.x)
    }
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            pos: Vec3::ZERO,
            zoom: 1.0,
            fov: 90f32.to_radians(),
            rotation: Vec3::ZERO,
        }
    }
}

pub struct GlobalCamera {
    camera: Camera,
    ratio: f32,
    updated: bool,
}

impl GlobalCamera {
    pub(super) fn new(size: Vec2) -> Self {
        Self {
            camera: Camera::default(),
            ratio: size.x / size.y,
            updated: true,
        }
    }

    pub fn get(&self) -> &Camera {
        &self.camera
    }

    pub fn set(&mut self, camera: Camera) {
        self.camera = camera;
        self.updated = true;
    }

    pub(super) fn on_window_resize(&mut self, size: Vec2) {
        self.updated = true;
        self.ratio = size.x / size.y;
    }

    pub(super) fn updated(&mut self) -> bool {
        mem::replace(&mut self.updated, false)
    }

    pub(super) fn matrix(&self) -> Mat4 {
        self.camera.matrix(self.ratio)
    }
}

pub(super) fn free_camera(
    _: &Update,
    mut global: Res<GlobalCamera>,
    clock: Res<Clock>,
    input: Res<Input>,
) {
    use crate::input::KeyCode::*;

    const SPEED: f32 = 6.;
    const DELTA_TO_RAD: f32 = 0.01;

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
        camera.pos += camera.rotation_quat() * move_vec.normalize() * SPEED * dt;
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
    camera.rotation.x = camera
        .rotation
        .x
        .clamp(-85f32.to_radians(), 85f32.to_radians());

    global.set(camera);
}
