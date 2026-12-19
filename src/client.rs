use crate::{
    core::{Executor, Game, GameModule, Res},
    render::{Draw, RenderModule, do_draw},
};
use glam::{UVec2, uvec2};
use std::{mem, sync::Arc};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowAttributes, WindowId},
};

pub struct Update;
pub struct WindowResize(pub UVec2);

const WINDOW_TITLE: &str = "astroleak";
const WINDOW_SIZE: UVec2 = uvec2(1080, 720);

pub fn run_game_client() {
    let event_loop = EventLoop::new().expect("Failed to create event loop");

    let mut state = AppState::Uninitialized;
    event_loop.set_control_flow(ControlFlow::Poll);
    event_loop.run_app(&mut state);
}

enum AppState {
    Uninitialized,
    Active { executor: Executor },
    Invalidated,
}

impl ApplicationHandler for AppState {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !matches!(self, AppState::Uninitialized) {
            return;
        }

        let attr = WindowAttributes::default()
            .with_title(WINDOW_TITLE)
            .with_inner_size(PhysicalSize::new(WINDOW_SIZE.x, WINDOW_SIZE.y));
        let window = event_loop
            .create_window(attr)
            .expect("Failed to create window");
        let module = ClientModule { window };
        let executor = Executor::new(module);

        *self = AppState::Active { executor };
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Self::Active { executor } = self else {
            return;
        };

        match event {
            WindowEvent::Resized(size) => {
                executor.run_event(WindowResize(uvec2(size.width, size.height)))
            }
            WindowEvent::CloseRequested => executor.shutdown(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Self::Active { executor } = self else {
            return;
        };

        executor.run_event(Update);
        executor.run_command(do_draw);

        if executor.shutdown_requested() {
            event_loop.exit();
        }
    }
}

struct ClientModule {
    window: Window,
}

impl GameModule for ClientModule {
    fn setup(self, game: &mut Game) {
        game.add_module(RenderModule {
            window: self.window,
        });
    }
}
