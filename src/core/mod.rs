use crate::core::{
    resources::Resources,
    systems::{IntoSystem, Systems},
};
mod execution;
mod inject;
mod resources;
mod systems;

pub use execution::run_game;
pub use systems::SystemResult;

#[derive(Default)]
pub struct Game {
    resources: Resources,
    systems: Systems,
}

impl Game {
    pub fn add_resource<R: 'static>(&mut self, resource: R) -> &mut Self {
        self.resources.push(resource);
        self
    }

    pub fn add_system<M>(&mut self, order: i32, system: impl IntoSystem<M>) -> &mut Self {
        let mut system = system.into_system(&self.resources);
        system.order = order;
        self.systems.add_system(system);
        self
    }

    pub fn add_module<M: GameModule>(&mut self, module: M) -> &mut Self {
        module.setup(self);
        self
    }
}

pub trait GameModule {
    fn setup(self, game: &mut Game);
}

impl<F> GameModule for F
where
    F: FnOnce(&mut Game),
{
    fn setup(self, game: &mut Game) {
        self(game);
    }
}
