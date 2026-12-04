use crate::core::{
    Game, GameModule,
    resources::Resources,
    systems::{ListenersIter, SystemResult},
};
use log::error;
use std::{
    any::{Any, TypeId, type_name},
    collections::{BTreeMap, VecDeque, btree_map::Entry},
    marker::PhantomData,
    vec,
};

pub trait FrameFn<M> {
    type Prepared: 'static;

    fn prepare(self, res: &Resources) -> Self::Prepared;

    /// # Safety
    /// No resources must be borrowed, while calling this method
    unsafe fn run(prepared: &Self::Prepared, recorder: &mut CommandsRecorder) -> SystemResult;
}

pub trait FnCommand<M> {
    type Cache: 'static;

    fn new_cache(res: &Resources) -> Self::Cache;

    /// # Safety
    /// No resources must be borrowed, while calling this method
    unsafe fn run(self, cache: &Self::Cache, recorder: &mut CommandsRecorder) -> SystemResult;
}

type CommandsCache = BTreeMap<TypeId, Box<dyn Any>>;

trait DynFnCommand {
    /// # Safety
    /// No resources must be borrowed, while calling this method
    unsafe fn run(
        self: Box<Self>,
        cache: &mut CommandsCache,
        res: &Resources,
        recorder: &mut CommandsRecorder,
    ) -> SystemResult;
}

struct SpecializedFnCommand<F, M>(F, PhantomData<M>);
impl<F: FnCommand<M>, M> DynFnCommand for SpecializedFnCommand<F, M> {
    unsafe fn run(
        self: Box<Self>,
        cache: &mut CommandsCache,
        res: &Resources,
        recorder: &mut CommandsRecorder,
    ) -> SystemResult {
        match cache.entry(TypeId::of::<F::Cache>()) {
            Entry::Vacant(vacant) => {
                let cache = F::new_cache(res);
                let res = unsafe { (*self).0.run(&cache, recorder) };
                vacant.insert(Box::new(cache));
                res
            }
            Entry::Occupied(occupied) => {
                let cache = occupied
                    .get()
                    .downcast_ref()
                    .expect("invalid commands cache");
                unsafe { (*self).0.run(cache, recorder) }
            }
        }
    }
}

pub fn run_game<F: FrameFn<M>, M>(base: impl GameModule, frame: F) {
    let mut game = Game::default();
    game.add_module(base);

    let frame = frame.prepare(&game.resources);
    let mut cache = CommandsCache::new();
    let mut state = ExecutionState {
        shutdown: false,
        modules_queue: VecDeque::new(),
    };

    'main: loop {
        for module in state.modules_queue.drain(..) {
            module(&mut game);
        }

        let mut tasks = vec![];
        loop {
            tasks.push(Task::from_action(TaskAction::Frame));

            while let Some(task) = tasks.last_mut() {
                match unsafe { task.run::<F, M>(&game, &mut cache, &frame, &mut state) } {
                    Some(new_task) => tasks.push(new_task),
                    None => {
                        tasks.pop();
                    }
                };
            }

            if state.shutdown {
                break 'main;
            }

            if !state.modules_queue.is_empty() {
                break;
            }
        }
    }
}

struct ExecutionState {
    shutdown: bool,
    #[allow(clippy::type_complexity)]
    modules_queue: VecDeque<Box<dyn FnOnce(&mut Game)>>,
}

struct Task<'g> {
    action: Option<TaskAction<'g>>,
    commands: vec::IntoIter<Command<'g>>,
}

impl<'g> Task<'g> {
    fn from_action(action: TaskAction<'g>) -> Self {
        Self {
            action: Some(action),
            commands: Default::default(),
        }
    }

    unsafe fn run<F: FrameFn<M>, M>(
        &mut self,
        game: &'g Game,
        cache: &mut CommandsCache,
        frame_fn: &F::Prepared,
        state: &mut ExecutionState,
    ) -> Option<Task<'g>> {
        use TaskAction::*;
        loop {
            if let Some(command) = self.commands.next() {
                return match command {
                    Command::Event(executor) => Some(Task::from_action(Event(executor))),
                    Command::FnCommand(command) => Some(Task::from_action(FnCommand(command))),
                };
            }

            if let Some(Event(executor)) = &mut self.action {
                if let Some(commands) = unsafe { executor.run(game, state) } {
                    self.commands = commands.into_iter();
                } else {
                    self.action = None;
                }
            } else if let Some(action) = self.action.take() {
                let mut recorder = CommandsRecorder::new(game, state);
                match action {
                    FnCommand(command) => {
                        let res = unsafe { command.run(cache, &game.resources, &mut recorder) };
                        match res {
                            Ok(_) => self.commands = recorder.commands.into_iter(),
                            Err(err) => error!("failed to execute command: {err}"),
                        }
                    }
                    Frame => {
                        let res = unsafe { F::run(frame_fn, &mut recorder) };
                        match res {
                            Ok(_) => self.commands = recorder.commands.into_iter(),
                            Err(err) => error!("failed to execute frame: {err}"),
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
    unsafe fn run<'g>(
        &mut self,
        game: &'g Game,
        state: &mut ExecutionState,
    ) -> Option<Vec<Command<'g>>>;
}

struct EventExecutor<'a, E> {
    event: E,
    listeners: ListenersIter<'a, E>,
}

impl<'a, E> DynEventExecutor for EventExecutor<'a, E> {
    unsafe fn run<'g>(
        &mut self,
        game: &'g Game,
        state: &mut ExecutionState,
    ) -> Option<Vec<Command<'g>>> {
        for listener in self.listeners.by_ref() {
            let mut recorder = CommandsRecorder::new(game, state);
            let res = unsafe { listener.invoke(&self.event, &mut recorder) };
            match res {
                Ok(_) => return Some(recorder.commands),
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

enum Command<'a> {
    Event(Box<dyn DynEventExecutor + 'a>),
    FnCommand(Box<dyn DynFnCommand>),
}

pub struct CommandsRecorder<'g, 's> {
    game: &'g Game,
    state: &'s mut ExecutionState,
    commands: Vec<Command<'g>>,
}

impl<'g, 's> CommandsRecorder<'g, 's> {
    fn new(game: &'g Game, state: &'s mut ExecutionState) -> Self {
        Self {
            game,
            state,
            commands: vec![],
        }
    }

    fn add_module(&mut self, module: impl GameModule + 'static) {
        self.state
            .modules_queue
            .push_front(Box::new(|game| module.setup(game)));
    }

    fn add_command<M: 'static>(&mut self, command: impl FnCommand<M> + 'static) {
        let command = Box::new(SpecializedFnCommand(command, PhantomData));
        self.commands.push(Command::FnCommand(command));
    }

    fn add_event(&mut self, event: impl Any) {
        if let Some(listeners) = self.game.systems.get_listeners() {
            let executor = EventExecutor { listeners, event };
            self.commands.push(Command::Event(Box::new(executor)));
        }
    }

    fn shutdown(&mut self) {
        self.state.shutdown = true;
    }
}

pub struct Commands<'r, 'g, 's>(pub(super) &'r mut CommandsRecorder<'g, 's>);

impl Commands<'_, '_, '_> {
    pub fn module(&mut self, module: impl GameModule + 'static) {
        self.0.add_module(module);
    }

    pub fn shutdown(&mut self) {
        self.0.shutdown();
    }

    pub fn enable_group(&mut self, group: impl Any) {
        self.module(|game: &mut Game| {
            game.enable_group(group);
        })
    }

    pub fn disable_group(&mut self, group: impl Any) {
        self.module(|game: &mut Game| {
            game.disable_group(group);
        })
    }

    pub fn command<M: 'static>(&mut self, command: impl FnCommand<M> + 'static) {
        self.0.add_command(command);
    }

    pub fn event(&mut self, event: impl Any) {
        self.0.add_event(event);
    }
}
