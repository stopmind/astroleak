use crate::core::{resources::Resources, systems::Systems};
use std::any::{Any, TypeId};

mod execution;
mod inject;
mod resources;
mod systems;
mod tests;

pub use execution::{Command, Commands, run_game, run_game_sync};
pub use inject::{Res, SystemArg, SystemArgsTuple};
pub use systems::{System, SystemResult};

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

    pub fn add_system<M: 'static>(
        &mut self,
        order: i32,
        system: impl System<M> + 'static,
    ) -> &mut Self {
        let mut system = system.into_system(&self.resources);
        system.order = order;
        self.systems.add_system(system);
        self
    }

    pub fn add_module<M: GameModule>(&mut self, module: M) -> &mut Self {
        module.setup(self);
        self
    }

    pub fn enable_group(&mut self, group: impl Any) -> &mut Self {
        self.systems.enable_group(group.type_id());
        self
    }

    pub fn disable_group(&mut self, group: impl Any) -> &mut Self {
        self.systems.disable_group(group.type_id());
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
