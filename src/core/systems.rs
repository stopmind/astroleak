use crate::core::{execution::Commands, inject::SystemArgsTuple, resources::Resources};
use std::{
    any::{Any, TypeId},
    collections::{BTreeMap, BTreeSet, btree_map::Entry},
    marker::PhantomData,
    mem,
    ops::Deref,
    rc::Rc,
    slice,
};
use thiserror::Error;

#[derive(Error, Debug)]
#[error("system error")]
pub struct SystemError;

pub type SystemResult<T = ()> = Result<T, SystemError>;

pub trait System<M> {
    type Args: SystemArgsTuple;
    type Event;

    fn call<'r, 'g: 'r>(
        &self,
        event: &Self::Event,
        args: <Self::Args as SystemArgsTuple>::Value<'_, 'r, 'g, '_>,
    ) -> SystemResult;

    fn into_system(self, res: &Resources) -> SystemRecord
    where
        Self: Sized + 'static,
        M: 'static,
    {
        let listener = FnListener {
            system: self,
            cache: Self::Args::make_cache(res),
            phantom: PhantomData,
        };
        SystemRecord::from_listener(listener)
    }

    fn with_group(self, group: impl Any) -> WithGroup<Self>
    where
        Self: Sized,
    {
        WithGroup(self, group.type_id())
    }
}

pub struct WithGroup<S>(S, TypeId);
impl<M, S: System<M>> System<M> for WithGroup<S>
where
    S: 'static,
    M: 'static,
{
    type Args = S::Args;
    type Event = S::Event;

    fn call<'r, 'g: 'r>(
        &self,
        event: &S::Event,
        args: <S::Args as SystemArgsTuple>::Value<'_, 'r, 'g, '_>,
    ) -> SystemResult {
        self.0.call(event, args)
    }

    fn into_system(self, res: &Resources) -> SystemRecord {
        let mut system = self.0.into_system(res);
        system.groups.push(self.1);
        system
    }
}

pub struct SystemRecord {
    pub(super) order: i32,
    groups: Vec<TypeId>,
    active_groups: usize,
    listener: Rc<dyn ActivableListener>,
}

impl SystemRecord {
    fn from_listener<L: Listener>(listener: L) -> Self {
        Self {
            order: 0,
            groups: vec![],
            active_groups: 0,
            listener: Rc::new(listener),
        }
    }

    fn activate(&self, systems: &mut ActiveSystems) {
        self.listener.clone().activate(self.order, systems);
    }

    fn deactivate(&self, systems: &mut ActiveSystems) {
        self.listener.clone().deactivate(systems);
    }
}

#[derive(Default)]
pub struct Systems {
    systems: Vec<SystemRecord>,
    groups: BTreeMap<TypeId, Vec<usize>>,
    active: ActiveSystems,

    pub active_groups: BTreeSet<TypeId>,
}

impl Systems {
    pub fn add_system(&mut self, mut system: SystemRecord) {
        let idx = self.systems.len();

        system.active_groups = 0;
        for group in &system.groups {
            self.groups.entry(*group).or_default().push(idx);

            if self.active_groups.contains(group) {
                system.active_groups += 1;
            }
        }

        if system.active_groups == system.groups.len() {
            system.activate(&mut self.active);
        }

        self.systems.push(system);
    }

    pub fn set_active_groups(&mut self, active_groups: BTreeSet<TypeId>) {
        let current_groups = mem::take(&mut self.active_groups);
        for group in current_groups.difference(&active_groups) {
            self.disable_group_inner(group);
        }

        for group in active_groups.difference(&current_groups) {
            self.enable_group_inner(group);
        }

        self.active_groups = active_groups;
    }

    pub fn enable_group(&mut self, group: TypeId) {
        self.enable_group_inner(&group);
        self.active_groups.insert(group);
    }

    pub fn disable_group(&mut self, group: TypeId) {
        self.disable_group_inner(&group);
        self.active_groups.remove(&group);
    }

    pub fn get_listeners<E: 'static>(&self) -> Option<ListenersIter<'_, E>> {
        self.active.get(&TypeId::of::<E>()).map(|l| {
            l.downcast_ref::<Listeners<E>>()
                .expect(INVALID_SYSTEMS_MSG)
                .iter()
        })
    }

    fn enable_group_inner(&mut self, group: &TypeId) {
        let Some(systems) = self.groups.get(group) else {
            return;
        };
        for system in systems {
            let system = &mut self.systems[*system];

            system.active_groups += 1;
            if system.active_groups == system.groups.len() {
                system.activate(&mut self.active);
            }
        }
    }

    fn disable_group_inner(&mut self, group: &TypeId) {
        let Some(systems) = self.groups.get(group) else {
            return;
        };
        for system in systems {
            let system = &mut self.systems[*system];
            if system.active_groups == system.groups.len() {
                system.deactivate(&mut self.active);
            }

            system.active_groups -= 1;
        }
    }
}

pub trait CallableListener<E> {
    /// # Safety
    /// Listener can borrow resources that was provided in `IntoSystem::into_system()`.
    /// So they must not be borrowed, when calling this function.
    unsafe fn call<'r, 'g, 's>(&self, event: &E, recorder: Commands<'r, 'g, 's>) -> SystemResult;
}

trait ActivableListener {
    fn activate(self: Rc<Self>, order: i32, systems: &mut ActiveSystems);
    fn deactivate(self: Rc<Self>, systems: &mut ActiveSystems);
}

pub(super) trait Listener: 'static {
    type Event;

    /// # Safety
    /// Listener can borrow resources that was provided in `IntoSystem::into_system()`.
    /// So they must not be borrowed, when calling this function.
    unsafe fn call<'r, 'g, 's>(
        &self,
        event: &Self::Event,
        recorder: Commands<'r, 'g, 's>,
    ) -> SystemResult;
}

impl<L: Listener> CallableListener<L::Event> for L {
    unsafe fn call<'r, 'g, 's>(
        &self,
        event: &L::Event,
        recorder: Commands<'r, 'g, 's>,
    ) -> SystemResult {
        unsafe { Listener::call(self, event, recorder) }
    }
}

impl<L: Listener> ActivableListener for L {
    fn activate(self: Rc<Self>, order: i32, systems: &mut ActiveSystems) {
        let event_type = TypeId::of::<L::Event>();
        match systems.entry(event_type) {
            Entry::Vacant(entry) => {
                entry.insert(Box::new(Listeners::with(order, self)));
            }
            Entry::Occupied(mut entry) => entry
                .get_mut()
                .downcast_mut::<Listeners<L::Event>>()
                .expect(INVALID_SYSTEMS_MSG)
                .add(order, self),
        };
    }

    fn deactivate(self: Rc<Self>, systems: &mut ActiveSystems) {
        let event_type = TypeId::of::<L::Event>();
        if let Some(listeners) = systems.get_mut(&event_type) {
            let listeners = listeners
                .downcast_mut::<Listeners<L::Event>>()
                .expect(INVALID_SYSTEMS_MSG);

            listeners.remove(&(self as Rc<dyn CallableListener<L::Event>>));
        }
    }
}

struct FnListener<S: System<M>, M> {
    system: S,
    cache: <S::Args as SystemArgsTuple>::Cache,
    phantom: PhantomData<M>,
}

impl<S: System<M> + 'static, M: 'static> Listener for FnListener<S, M> {
    type Event = S::Event;

    unsafe fn call<'r, 'g, 's>(
        &self,
        event: &Self::Event,
        recorder: Commands<'r, 'g, 's>,
    ) -> SystemResult {
        let args = unsafe { S::Args::get(&self.cache, recorder) };
        self.system.call(event, args)
    }
}

/// holds `Listeners<E>`'s
type ActiveSystems = BTreeMap<TypeId, Box<dyn Any>>;

const INVALID_SYSTEMS_MSG: &str = "invalid ActiveSystems state";

struct Listeners<E> {
    inner: Vec<(i32, Rc<dyn CallableListener<E>>)>,
}

impl<E> Listeners<E> {
    fn with(order: i32, listener: Rc<dyn CallableListener<E>>) -> Self {
        Self {
            inner: vec![(order, listener)],
        }
    }

    fn add(&mut self, order: i32, listener: Rc<dyn CallableListener<E>>) {
        let (Ok(idx) | Err(idx)) = self.inner.binary_search_by_key(&order, |&(order, _)| order);
        self.inner.insert(idx, (order, listener));
    }

    fn remove(&mut self, listener: &Rc<dyn CallableListener<E>>) {
        self.inner
            .iter()
            .position(|(_, current)| Rc::ptr_eq(current, listener))
            .map(|index| self.inner.remove(index));
    }

    fn iter(&self) -> ListenersIter<'_, E> {
        ListenersIter {
            inner: self.inner.iter(),
        }
    }
}

pub struct ListenersIter<'a, E> {
    inner: slice::Iter<'a, (i32, Rc<dyn CallableListener<E>>)>,
}

impl<'a, E> Iterator for ListenersIter<'a, E> {
    type Item = &'a dyn CallableListener<E>;
    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|(_, listener)| listener.deref())
    }
}
