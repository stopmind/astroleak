//! ## The coordinate system:
//! ```
//! | Y    Z
//! |    /
//! |  /
//! |/______X
//! ```

mod backend;
mod camera;
mod canvas;
mod color;
mod render3d;
mod shaders;
mod utils;
mod texture;

use crate::{
    client::WindowResize,
    core::{Commands, Game, GameModule, Res},
    render::shaders::Shaders,
};
use glam::*;
use log::error;
use winit::window::Window;

pub use backend::RenderBackend;
#[allow(unused_imports)]
pub use camera::{Camera, GlobalCamera};
#[allow(unused_imports)]
pub use canvas::{Canvas, Vertex2D};
pub use color::Color;
#[allow(unused_imports)]
pub use render3d::{Render3D, Vertex3D};
#[allow(unused_imports)]
pub use texture::Texture;

pub struct Draw2D;
pub struct Draw3D;

pub struct RenderModule {
    pub window: Window,
}

impl GameModule for RenderModule {
    fn setup(self, game: &mut Game) {
        let size = self.window.inner_size();
        let size = vec2(size.width as f32, size.height as f32);

        let backend = RenderBackend::init(self.window);
        let shaders = Shaders::load(backend.device());
        let render3d = Render3D::new(&backend, &shaders);
        let canvas = Canvas::new(&backend, &shaders, size);

        game.add_resource(backend)
            .add_resource(render3d)
            .add_resource(canvas)
            .add_resource(GlobalCamera::new(size))
            .add_system(0, camera::free_camera)
            .add_system(0, on_window_resize);
    }
}

pub fn do_draw(
    mut cmd: Commands,
    mut backend: Res<RenderBackend>,
    render3d: Res<Render3D>,
    mut camera: Res<GlobalCamera>,
) {
    if let Some(frame) = backend.begin_frame() {
        if camera.updated() {
            render3d.update_matrix(camera.matrix());
        }
        render3d.begin(frame);
        cmd.event(Draw3D);
        cmd.event(Draw2D);
        cmd.command(|mut backend: Res<RenderBackend>, mut canvas: Res<Canvas>| {
            let Some(frame) = backend.frame_mut() else {
                error!("frame finished earlier than expected!");
                return;
            };

            canvas.finish(frame);
            backend.end_frame()
        });
    }
}

fn on_window_resize(
    WindowResize(size): &WindowResize,
    mut render: Res<RenderBackend>,
    mut camera: Res<GlobalCamera>,
) {
    render.resize(*size);
    camera.on_window_resize(size.as_vec2());
}
