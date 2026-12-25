use crate::{
    core::{Commands, Executor, Game, GameModule, Res},
    input,
    input::{InputModule, KeyPressed, KeyReleased, MouseMoved},
    render::{Canvas, Color, Draw2D, RenderModule, do_draw},
};
use glam::{uvec2, vec2, UVec2, Vec2};
use std::time::Instant;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, KeyEvent, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::PhysicalKey,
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
    let _ = event_loop.run_app(&mut state);
}

pub struct Clock {
    last_update: Instant,
    delta_time: f32,
}

impl Clock {
    fn new() -> Self {
        Self {
            last_update: Instant::now(),
            delta_time: 0.0,
        }
    }

    fn update(&mut self) {
        let now = Instant::now();
        self.delta_time = now.duration_since(self.last_update).as_secs_f32();
        self.last_update = now;
    }

    pub fn delta_time(&self) -> f32 {
        self.delta_time
    }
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
        _: &ActiveEventLoop,
        _: WindowId,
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
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        state,
                        physical_key: PhysicalKey::Code(key),
                        ..
                    },
                ..
            } => match state {
                ElementState::Pressed => executor.run_event(KeyPressed(key)),
                ElementState::Released => executor.run_event(KeyReleased(key)),
            },
            WindowEvent::CursorMoved { position, .. } => {
                executor.run_event(MouseMoved(vec2(position.x as _, position.y as _)))
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Self::Active { executor } = self else {
            return;
        };

        executor.run_command(do_frame);
        if executor.shutdown_requested() {
            *self = Self::Invalidated;
            event_loop.exit();
        }
    }
}

fn do_frame(mut cmd: Commands, mut clock: Res<Clock>) {
    clock.update();
    cmd.event(Update);
    cmd.command(do_draw);
    cmd.command(input::end_frame)
}

struct ClientModule {
    window: Window,
}

impl GameModule for ClientModule {
    fn setup(self, game: &mut Game) {
        let render = RenderModule {
            window: self.window,
        };
        game.add_resource(Clock::new())
            .add_module(InputModule)
            .add_module(render)
            .add_system(0, draw_test_scene_2d);
    }
}

fn draw_test_scene_2d(_: &Draw2D, mut canvas: Res<Canvas>) {
    canvas.draw(
        None,
        Vec2::ZERO,
        Vec2::ZERO,
        Vec2::ONE * 5.,
        vec2(200.0, 10.0),
        Color::from_u8(255, 0, 0, 255),
    );
}
