use crate::core::{
    Game, GameModule, System,
    inject::SystemArgsTuple,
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
        }
    }
}

pub struct Executor {
    game: Game,
    commands_cache: CommandsCache,
    state: ExecutionState,
}

impl Executor {
    pub fn new(base: impl GameModule) -> Self {
        let mut game = Game::default();
        game.add_module(base);

        Self {
            game,
            commands_cache: CommandsCache::new(),
            state: ExecutionState {
                shutdown: false,
                modules_queue: VecDeque::new(),
            },
        }
    }

    pub fn shutdown(&mut self) {
        self.state.shutdown = true;
    }

    pub fn shutdown_requested(&self) -> bool {
        self.state.shutdown
    }

    pub fn prepare_frame(&mut self) {
        for module in self.state.modules_queue.drain(..) {
            module(&mut self.game);
        }
    }

    fn run_task<F>(&mut self, task_fn: F)
    where
        F: for<'g> FnOnce(&'g Game) -> Option<Task<'g>>,
    {
        let Some(task) = task_fn(&self.game) else {
            return;
        };
        let mut tasks = vec![task];

        while let Some(task) = tasks.last_mut() {
            match unsafe { task.run(&self.game, &mut self.commands_cache, &mut self.state) } {
                Some(new_task) => tasks.push(new_task),
                None => {
                    tasks.pop();
                }
            };
        }
    }

    pub fn run_event<E: 'static>(&mut self, event: E) {
        self.run_task(|game| {
            EventExecutor::from_event_prepared(game, event)
                .map(|executor| Task::from_action(TaskAction::Event(Box::new(executor))))
        })
    }

    pub fn run_command<M: 'static>(&mut self, command: impl Command<M> + 'static) {
        let command = Box::new(SpecializedFnCommand(command, PhantomData));
        let task = Task::from_action(TaskAction::FnCommand(command));
        self.run_task(|_| Some(task))
    }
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

    unsafe fn run<'s>(
        &mut self,
        game: &'g Game,
        cache: &mut CommandsCache,
        state: &'s mut ExecutionState,
    ) -> Option<Task<'g>> {
        use TaskAction::*;

        loop {
            for command in &mut self.commands {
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
                let recorder = Commands {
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

impl<E: 'static> EventExecutor<'_, E> {
    fn from_event(event: E) -> EventExecutor<'static, E> {
        EventExecutor {
            event,
            listeners: ListenersIter::default(),
        }
    }

    fn from_event_prepared(game: &Game, event: E) -> Option<EventExecutor<'_, E>> {
        game.systems
            .get_listeners()
            .map(|listeners| EventExecutor { event, listeners })
    }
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
            };
        }

        None
    }

    fn into_task(self: Box<Self>, game: &'_ Game) -> Option<Task<'_>> {
        game.systems.get_listeners::<E>().map(move |listeners| {
            let this = Box::map(self, |this| EventExecutor {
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
        let executor = EventExecutor::from_event(event);
        self.commands.push(CommandRecord::Event(Box::new(executor)));
    }

    pub fn command<M: 'static>(&mut self, command: impl Command<M> + 'static) {
        let command = Box::new(SpecializedFnCommand(command, PhantomData));
        self.commands.push(CommandRecord::FnCommand(command));
    }
}
