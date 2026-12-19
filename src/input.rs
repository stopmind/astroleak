use crate::core::{Game, GameModule, Res};
use glam::Vec2;
use winit::event::MouseButton;

pub use winit::keyboard::KeyCode;

pub struct InputModule;
impl GameModule for InputModule {
    fn setup(self, game: &mut Game) {
        game.add_resource(Input::default())
            .add_system(0, on_key_pressed)
            .add_system(0, on_key_released)
            .add_system(0, on_mouse_moved);
    }
}

pub struct KeyPressed(pub KeyCode);
pub struct KeyReleased(pub KeyCode);
pub struct MouseMoved(pub Vec2);

pub fn end_frame(mut input: Res<Input>) {
    input.end_frame();
}

fn on_key_pressed(KeyPressed(key): &KeyPressed, mut input: Res<Input>) {
    input.key_pressed(*key);
}

fn on_key_released(KeyReleased(key): &KeyReleased, mut input: Res<Input>) {
    input.key_released(*key);
}

fn on_mouse_moved(MouseMoved(pos): &MouseMoved, mut input: Res<Input>) {
    input.update_mouse_pos(*pos)
}

#[derive(Default)]
struct KeyState {
    down: bool,
    changed_this_frame: bool,
}

#[derive(Default)]
pub struct Input {
    keys: Vec<KeyState>,
    mouse_pos: Vec2,
    mouse_delta: Vec2,
}

impl Input {
    pub fn is_key_down(&self, key: KeyCode) -> bool {
        self.keys.get(key as usize).is_some_and(|k| k.down)
    }

    pub fn is_key_pressed(&self, key: KeyCode) -> bool {
        self.keys
            .get(key as usize)
            .is_some_and(|k| k.down && k.changed_this_frame)
    }

    pub fn is_key_up(&self, key: KeyCode) -> bool {
        !self.is_key_down(key)
    }

    pub fn is_key_released(&self, key: KeyCode) -> bool {
        self.keys
            .get(key as usize)
            .is_some_and(|k| !k.down && k.changed_this_frame)
    }

    pub fn mouse_pos(&self) -> Vec2 {
        self.mouse_pos
    }

    pub fn mouse_delta_pos(&self) -> Vec2 {
        self.mouse_delta
    }

    fn end_frame(&mut self) {
        self.mouse_delta = Vec2::ZERO;
        for key in self.keys.iter_mut() {
            key.changed_this_frame = false;
        }
    }

    fn get_key_state(&mut self, key: KeyCode) -> &mut KeyState {
        if let Some(state) = self.keys.get_mut(key as usize) {
            state
        } else {
            let count = key as usize + 1 - self.keys.len();
            self.keys.extend((0..count).map(|_| KeyState::default()));
            &mut self.keys[key as usize]
        }
    }

    fn key_released(&mut self, key: KeyCode) {
        let state = self.get_key_state(key);
        state.changed_this_frame = true;
        state.down = false;
    }

    fn key_pressed(&mut self, key: KeyCode) {
        let state = self.get_key_state(key);
        state.changed_this_frame = true;
        state.down = true;
    }

    pub fn update_mouse_pos(&mut self, pos: Vec2) {
        self.mouse_delta = pos - self.mouse_pos;
        self.mouse_pos = pos;
    }
}
