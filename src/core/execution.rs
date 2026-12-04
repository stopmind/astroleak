use crate::core::{
    Game, GameModule,
    execution::TaskAction::Event,
    resources::Resources,
    systems::{ListenersIter, SystemResult},
};
use log::error;
use std::{
    any::{Any, TypeId, type_name},
    collections::{BTreeMap, btree_map::Entry},
    vec,
};
use std::marker::PhantomData;

pub trait FrameFn<M> {
    type Prepared: 'static;

    fn prepare(self, res: &Resources) -> Self::Prepared;

    /// # Safety
    /// No resources must be borrowed, while calling this method
    unsafe fn run(prepared: &Self::Prepared) -> SystemResult;
}

pub trait FnCommand<M> {
    type Cache: 'static;

    fn new_cache(res: &Resources) -> Self::Cache;

    /// # Safety
    /// No resources must be borrowed, while calling this method
    unsafe fn run(self, cache: &Self::Cache) -> SystemResult;
}

type CommandsCache = BTreeMap<TypeId, Box<dyn Any>>;

trait DynFnCommand {
    /// # Safety
    /// No resources must be borrowed, while calling this method
    unsafe fn run(self: Box<Self>, cache: &mut CommandsCache, res: &Resources) -> SystemResult;
}

struct SpecializedFnCommand<F, M>(F, PhantomData<M>);
impl<F: FnCommand<M>, M> DynFnCommand for SpecializedFnCommand<F, M> {
    unsafe fn run(self: Box<Self>, cache: &mut CommandsCache, res: &Resources) -> SystemResult {
        match cache.entry(TypeId::of::<F::Cache>()) {
            Entry::Vacant(vacant) => {
                let cache = F::new_cache(res);
                let res = unsafe { (*self).0.run(&cache) };
                vacant.insert(Box::new(cache));
                res
            }
            Entry::Occupied(occupied) => {
                let cache = occupied
                    .get()
                    .downcast_ref()
                    .expect("invalid commands cache");
                unsafe { (*self).0.run(cache) }
            }
        }
    }
}

pub fn run_game<F: FrameFn<M>, M>(base: impl GameModule, frame: F) {
    let mut game = Game::default();
    game.add_module(base);

    let frame = frame.prepare(&game.resources);
    let mut cache = CommandsCache::new();
    let mut tasks = vec![];

    loop {
        tasks.push(Task::from_action(TaskAction::Frame));

        if let Some(task) = tasks.last_mut() {
            match unsafe { task.run::<F, M>(&game, &mut cache, &frame) } {
                Some(new_task) => tasks.push(new_task),
                None => {
                    tasks.pop();
                }
            };
        }
    }
}

struct Task<'a> {
    action: Option<TaskAction<'a>>,
    commands: vec::IntoIter<Command>,
}

impl<'a> Task<'a> {
    fn from_action(action: TaskAction<'a>) -> Self {
        Self {
            action: Some(action),
            commands: Default::default(),
        }
    }

    unsafe fn run<'g, F: FrameFn<M>, M>(
        &mut self,
        game: &'g Game,
        cache: &mut CommandsCache,
        frame_fn: &F::Prepared,
    ) -> Option<Task<'g>> {
        loop {
            for command in &mut self.commands {
                // TODO
            }

            if let Some(Event(executor)) = &mut self.action {
                if let Some(commands) = unsafe { executor.run(game) } {
                    self.commands = commands.commands.into_iter();
                } else {
                    self.action = None;
                }
            } else if let Some(action) = self.action.take() {
                match action {
                    TaskAction::FnCommand(command) => {
                        let recorder = CommandsRecorder::new(game);
                        let res = unsafe { command.run(cache, &game.resources) };
                        match res {
                            Ok(_) if !recorder.empty() => {
                                self.commands = recorder.commands.into_iter()
                            }
                            Err(err) => error!("failed to execute command: {err}"),
                            _ => (),
                        }
                    }
                    TaskAction::Frame => {
                        let recorder = CommandsRecorder::new(game);
                        let res = unsafe { F::run(frame_fn) };
                        match res {
                            Ok(_) if !recorder.empty() => {
                                self.commands = recorder.commands.into_iter()
                            }
                            Err(err) => error!("failed to execute frame: {err}"),
                            _ => (),
                        }
                    }
                    _ => unreachable!(),
                }
            } else {
                break;
            }
        }

        None
    }
}

enum TaskAction<'a> {
    Event(Box<dyn DynEventExecutor + 'a>),
    FnCommand(Box<dyn DynFnCommand>),
    Frame,
}

trait DynEventExecutor {
    unsafe fn run<'a>(&mut self, game: &'a Game) -> Option<CommandsRecorder<'a>>;
}

struct EventExecutor<'a, E> {
    event: E,
    listeners: ListenersIter<'a, E>,
}

impl<'a, E> DynEventExecutor for EventExecutor<'a, E> {
    unsafe fn run<'b>(&mut self, game: &'b Game) -> Option<CommandsRecorder<'b>> {
        for listener in self.listeners.by_ref() {
            let recorder = CommandsRecorder::new(game);
            let res = unsafe { listener.invoke(&self.event) };
            match res {
                Ok(_) if !recorder.empty() => return Some(recorder),
                Err(err) => error!(
                    "error occurred while processing event {}: {err}",
                    type_name::<E>()
                ),
                _ => (),
            };
        }

        None
    }
}

struct Command;

pub struct CommandsRecorder<'a> {
    game: &'a Game,
    commands: Vec<Command>,
}

impl<'a> CommandsRecorder<'a> {
    fn new(game: &'a Game) -> Self {
        Self {
            game,
            commands: vec![],
        }
    }

    fn empty(&self) -> bool {
        true
    }
}
