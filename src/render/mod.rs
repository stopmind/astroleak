//! ## The coordinate system:
//! ```
//! | Y    Z
//! |    /
//! |  /
//! |/______X
//! ```

mod base;
mod camera;
mod utils;

use crate::{
    client::{Clock, Update, WindowResize},
    core::{Commands, Game, GameModule, Res},
    input::Input,
};
use glam::*;
use log::warn;
use std::sync::Arc;
use winit::{keyboard::KeyCode::ShiftLeft, window::Window};

pub use base::Render;
use crate::render::camera::{free_camera, GlobalCamera, Camera};

pub struct RenderModule {
    pub window: Window,
}

impl GameModule for RenderModule {
    fn setup(self, game: &mut Game) {
        let size = self.window.inner_size();
        let size = vec2(size.width as f32, size.height as f32);

        game.add_resource(Render::init(self.window))
            .add_resource(GlobalCamera::new(size))
            .add_system(0, free_camera)
            .add_system(0, on_window_resize);
    }
}

pub struct Draw;

pub fn do_draw(
    mut cmd: Commands,
    mut render: Res<Render>,
    mut camera: Res<GlobalCamera>
) {
    if render.begin_frame() {
        if camera.updated() {
            render.set_3d_camera(camera.matrix())
        }
        render.begin_3d();
        cmd.event(Draw);
        cmd.command(|mut render: Res<Render>| render.end_frame());
    }
}

fn on_window_resize(
    WindowResize(size): &WindowResize,
    mut render: Res<Render>,
    mut camera: Res<GlobalCamera>
) {
    render.resize(*size);
    camera.on_window_resize(size.as_vec2());
}
