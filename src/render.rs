//! ## The coordinate system:
//! ```
//! | Y    Z
//! |    /
//! |  /
//! |/______X
//! ```

use crate::{
    Update,
    core::{Commands, Game, GameModule, Res},
};
use macroquad::{
    camera,
    camera::set_camera,
    color::*,
    input::*,
    math::*,
    miniquad::window::{screen_size, set_mouse_cursor},
    models::*,
    prelude::RenderPass,
    time::get_frame_time,
    window::clear_background,
};

pub struct RenderModule;
impl GameModule for RenderModule {
    fn setup(self, game: &mut Game) {
        game.add_resource(GlobalCamera::default())
            .add_system(0, free_camera)
            .add_system(0, test_mini_scene);
    }
}

pub struct Draw;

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
    pub fn matrix(&self, ratio: f32) -> Mat4 {
        let dir = self.rotation() * Vec3::Z;
        let up = Quat::from_rotation_z(-self.rotation.z) * -Vec3::Y;

        Mat4::perspective_lh(self.fov, ratio, 0., 100.) * Mat4::look_to_lh(self.pos, dir, up)
    }

    fn rotation(&self) -> Quat {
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

    fn update_ratio(&mut self) {
        let size = screen_size();
        let ratio = size.0 / size.1;
        if self.ratio != ratio {
            self.ratio = ratio;
            self.matrix = self.camera.matrix(ratio);
        }
    }
}

struct Mat4Camera(Mat4);
impl camera::Camera for Mat4Camera {
    fn matrix(&self) -> Mat4 {
        self.0
    }
    fn depth_enabled(&self) -> bool {
        true
    }
    fn render_pass(&self) -> Option<RenderPass> {
        None
    }
    fn viewport(&self) -> Option<(i32, i32, i32, i32)> {
        None
    }
}

pub fn do_draw(mut cmd: Commands, mut camera: Res<GlobalCamera>) {
    clear_background(RED);
    camera.update_ratio();
    set_camera(&Mat4Camera(camera.matrix));
    cmd.event(Draw);
}

fn free_camera(_: &Update, mut global: Res<GlobalCamera>) {
    use macroquad::input::KeyCode::*;

    const SPEED: f32 = 6.;
    const DELTA_TO_RAD: f32 = 0.4;
    const RAD: f32 = std::f32::consts::PI / 180.;

    let dt = get_frame_time();
    let mut camera = global.camera;

    let mut move_vec = Vec3::ZERO;
    if is_key_down(W) {
        move_vec += Vec3::Z
    }
    if is_key_down(S) {
        move_vec -= Vec3::Z
    }
    if is_key_down(A) {
        move_vec -= Vec3::X
    }
    if is_key_down(D) {
        move_vec += Vec3::X
    }

    if move_vec != Vec3::ZERO {
        camera.pos += camera.rotation() * move_vec.normalize() * SPEED * dt;
    }

    let mut y_move = 0.;
    if is_key_down(LeftShift) {
        y_move -= 1.
    }
    if is_key_down(Space) {
        y_move += 1.
    }
    camera.pos.y += y_move * SPEED * dt;

    set_cursor_grab(true);
    show_mouse(false);
    let mouse_delta = mouse_delta_position();
    camera.rotation.y += mouse_delta.x * DELTA_TO_RAD;
    camera.rotation.x += mouse_delta.y * DELTA_TO_RAD;
    camera.rotation.z = 10. * RAD;
    camera.rotation.x = camera.rotation.x.clamp(-85. * RAD, 85. * RAD);

    global.set(camera);
}

fn test_mini_scene(_: &Draw) {
    draw_line_3d(Vec3::ZERO, Vec3::X * 20., BLACK);
    draw_line_3d(Vec3::ZERO, Vec3::Y * 20., GREEN);
    draw_line_3d(Vec3::ZERO, Vec3::Z * 20., BLUE);

    draw_cube_wires(Vec3::ZERO, Vec3::ONE, WHITE);
}
