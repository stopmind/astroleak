use crate::core::{
    Game, GameModule, System,
    inject::SystemArgsTuple,
    resources::Resources,
    systems::{ListenersIter, SystemResult},
};
use log::{error, info};
use macroquad::window::next_frame;
use noise::Cache;
use std::{
    any::{Any, TypeId, type_name},
    collections::{BTreeMap, VecDeque, btree_map::Entry},
    marker::PhantomData,
    vec,
};

pub trait Command<M> {
    type Args: SystemArgsTuple;

    fn call(self, args: <Self::Args as SystemArgsTuple>::Value<'_>) -> SystemResult;
}

type CommandsCache = BTreeMap<TypeId, Box<dyn Any>>;

trait DynFnCommand {
    /// # Safety
    /// No resources must be borrowed, while calling this method
    unsafe fn run(
        self: Box<Self>,
        cache: &mut CommandsCache,
        res: &Resources,
        recorder: Commands<'_>,
    ) -> SystemResult;
}

struct SpecializedFnCommand<F, M>(F, PhantomData<M>);
impl<F: Command<M>, M> DynFnCommand for SpecializedFnCommand<F, M>
where
    <F as Command<M>>::Args: 'static,
{
    unsafe fn run(
        self: Box<Self>,
        cache: &mut CommandsCache,
        res: &Resources,
        recorder: Commands<'_>,
    ) -> SystemResult {
        match cache.entry(TypeId::of::<F::Args>()) {
            Entry::Vacant(vacant) => {
                let cache = <F::Args as SystemArgsTuple>::make_cache(res);
                let args = unsafe { <F::Args as SystemArgsTuple>::get(&cache, recorder) };
                let res = (*self).0.call(args);
                vacant.insert(Box::new(cache));
                res
            }
            Entry::Occupied(occupied) => {
                let cache = occupied
                    .get()
                    .downcast_ref()
                    .expect("invalid commands cache");
                let args = unsafe { <F::Args as SystemArgsTuple>::get(cache, recorder) };
                (*self).0.call(args)
            }
            _ => unreachable!(),
        }
    }
}

struct Executor<F: System<M>, M> {
    game: Game,
    frame: F,
    frame_cache: <<F as System<M>>::Args as SystemArgsTuple>::Cache,
    commands_cache: CommandsCache,
    state: ExecutionState,
}

impl<F: System<M, Event = ()>, M> Executor<F, M> {
    fn new(base: impl GameModule, frame: F) -> Self {
        let mut game = Game::default();
        game.add_module(base);

        let frame_cache = <F::Args as SystemArgsTuple>::make_cache(&game.resources);

        Self {
            game,
            frame,
            frame_cache,
            commands_cache: CommandsCache::new(),
            state: ExecutionState {
                shutdown: false,
                modules_queue: VecDeque::new(),
            },
        }
    }

    fn run_frame(&mut self) -> bool {
        for module in self.state.modules_queue.drain(..) {
            module(&mut self.game);
        }

        let mut tasks = vec![];

        tasks.push(Task::from_action(TaskAction::Frame));

        while let Some(task) = tasks.last_mut() {
            match unsafe {
                task.run::<F, M>(
                    &self.game,
                    &mut self.commands_cache,
                    &self.frame,
                    &self.frame_cache,
                    &mut self.state,
                )
            } {
                Some(new_task) => tasks.push(new_task),
                None => {
                    tasks.pop();
                }
            };
        }

        !self.state.shutdown
    }
}

pub async fn run_game<F: System<M, Event = ()>, M>(base: impl GameModule, frame: F) {
    let mut executor = Executor::new(base, frame);

    while executor.run_frame() {
        next_frame().await;
    }
}

pub fn run_game_sync<F: System<M, Event = ()>, M>(base: impl GameModule, frame: F) {
    let mut executor = Executor::new(base, frame);
    while executor.run_frame() {}
}

struct ExecutionState {
    shutdown: bool,
    #[allow(clippy::type_complexity)]
    modules_queue: VecDeque<Box<dyn FnOnce(&mut Game)>>,
}

struct Task<'g> {
    action: Option<TaskAction<'g>>,
    commands: vec::IntoIter<CommandRecord>,
}

impl<'g> Task<'g> {
    fn from_action(action: TaskAction<'g>) -> Self {
        Self {
            action: Some(action),
            commands: Default::default(),
        }
    }

    unsafe fn run<'s, F: System<M, Event = ()>, M>(
        &mut self,
        game: &'g Game,
        cache: &mut CommandsCache,
        frame_fn: &F,
        frame_fn_cache: &<F::Args as SystemArgsTuple>::Cache,
        state: &'s mut ExecutionState,
    ) -> Option<Task<'g>> {
        use TaskAction::*;

        loop {
            if let Some(command) = self.commands.next() {
                match command {
                    CommandRecord::Event(executor) => {
                        if let Some(task) = executor.into_task(game) {
                            return Some(task);
                        }
                    }
                    CommandRecord::FnCommand(command) => {
                        return Some(Task::from_action(FnCommand(command)));
                    }
                };
            }

            if let Some(Event(executor)) = &mut self.action {
                if let Some(commands) = unsafe { executor.run(game, state) } {
                    self.commands = commands.into_iter();
                } else {
                    self.action = None;
                }
            } else if let Some(action) = self.action.take() {
                let mut commands = vec![];
                let mut recorder = Commands {
                    game,
                    state,
                    commands: &mut commands,
                };
                match action {
                    FnCommand(command) => {
                        let res = unsafe { command.run(cache, &game.resources, recorder) };
                        match res {
                            Ok(_) => self.commands = commands.into_iter(),
                            Err(err) => error!("failed to execute command: {err}"),
                        }
                    }
                    Frame => {
                        let args =
                            unsafe { <F::Args as SystemArgsTuple>::get(frame_fn_cache, recorder) };
                        let res = F::call(frame_fn, &(), args);
                        match res {
                            Ok(_) => self.commands = commands.into_iter(),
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
    unsafe fn run(&mut self, game: &Game, state: &mut ExecutionState)
    -> Option<Vec<CommandRecord>>;

    fn into_task(self: Box<Self>, game: &'_ Game) -> Option<Task<'_>>;
}

struct EventExecutor<'a, E> {
    event: E,
    listeners: ListenersIter<'a, E>,
}

impl<'a, E: 'static> DynEventExecutor for EventExecutor<'a, E> {
    unsafe fn run(
        &mut self,
        game: &Game,
        state: &mut ExecutionState,
    ) -> Option<Vec<CommandRecord>> {
        for listener in self.listeners.by_ref() {
            let mut commands = vec![];
            let res = unsafe {
                listener.call(
                    &self.event,
                    Commands {
                        game,
                        state,
                        commands: &mut commands,
                    },
                )
            };
            match res {
                Ok(_) => return Some(commands),
                Err(err) => error!(
                    "error occurred while processing event {}: {err}",
                    type_name::<E>()
                ),
                _ => (),
            };
        }

        None
    }

    fn into_task(mut self: Box<Self>, game: &'_ Game) -> Option<Task<'_>> {
        game.systems.get_listeners::<E>().map(move |listeners| {
            let mut this = Box::map(self, |this| EventExecutor {
                event: this.event,
                listeners,
            });
            Task::from_action(TaskAction::Event(this))
        })
    }
}

enum CommandRecord {
    Event(Box<dyn DynEventExecutor>),
    FnCommand(Box<dyn DynFnCommand>),
}

pub struct Commands<'a> {
    game: &'a Game,
    state: &'a mut ExecutionState,
    commands: &'a mut Vec<CommandRecord>,
}

impl Commands<'_> {
    pub fn shutdown(&mut self) {
        self.state.shutdown = true;
    }

    pub fn module(&mut self, module: impl GameModule + 'static) {
        self.state
            .modules_queue
            .push_front(Box::new(|game| module.setup(game)));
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

    pub fn event(&mut self, event: impl Any) {
        let executor = EventExecutor {
            listeners: ListenersIter::default(),
            event,
        };
        self.commands.push(CommandRecord::Event(Box::new(executor)));
    }

    pub fn command<M: 'static>(&mut self, command: impl Command<M> + 'static) {
        let command = Box::new(SpecializedFnCommand(command, PhantomData));
        self.commands.push(CommandRecord::FnCommand(command));
    }
}
