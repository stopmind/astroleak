use crate::core::{
    resources::Resources,
    systems::{IntoSystem, Systems},
};

mod inject;
mod resources;
mod systems;

#[derive(Default)]
pub struct Game {
    resources: Resources,
    systems: Systems,
}

impl Game {
    pub fn add_resource<R: 'static>(mut self, resource: R) -> Self {
        self.resources.push(resource);
        self
    }

    pub fn add_system<M>(mut self, system: impl IntoSystem<M>) -> Self {
        let system = system.into_system(&self.resources);
        self.systems.add_system(system);
        self
    }
}
