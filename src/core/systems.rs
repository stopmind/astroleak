use crate::core::{execution::CommandsRecorder, resources::Resources};
use std::{
    any::{Any, TypeId},
    collections::{BTreeMap, BTreeSet, btree_map::Entry},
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

pub trait IntoSystem<M> {
    fn into_system(self, res: &Resources) -> System;
    fn with_group(self, group: impl Any) -> WithGroup<Self>
    where
        Self: Sized,
    {
        WithGroup(self, group.type_id())
    }
}

pub struct WithGroup<S>(S, TypeId);
impl<M, S: IntoSystem<M>> IntoSystem<M> for WithGroup<S> {
    fn into_system(self, res: &Resources) -> System {
        let mut system = self.0.into_system(res);
        system.groups.push(self.1);
        system
    }
}

pub struct System {
    pub(super) order: i32,
    groups: Vec<TypeId>,
    active_groups: usize,
    listener: Rc<dyn ActivableListener>,
}

impl System {
    pub(super) fn from_listener<L: Listener>(listener: L) -> Self {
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
    systems: Vec<System>,
    groups: BTreeMap<TypeId, Vec<usize>>,
    active: ActiveSystems,

    pub active_groups: BTreeSet<TypeId>,
}

impl Systems {
    pub fn add_system(&mut self, mut system: System) {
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

pub trait InvokableListener<E> {
    /// # Safety
    /// Listener can borrow resources that was provided in `IntoSystem::into_system()`.
    /// So they must not be borrowed, when calling this function.
    unsafe fn invoke(&self, event: &E, recorder: &mut CommandsRecorder) -> SystemResult;
}

trait ActivableListener {
    fn activate(self: Rc<Self>, order: i32, systems: &mut ActiveSystems);
    fn deactivate(self: Rc<Self>, systems: &mut ActiveSystems);
}

pub(super) trait Listener: 'static {
    type Event: 'static;

    /// # Safety
    /// Listener can borrow resources that was provided in `IntoSystem::into_system()`.
    /// So they must not be borrowed, when calling this function.
    unsafe fn invoke(&self, event: &Self::Event, recorder: &mut CommandsRecorder) -> SystemResult;
}

impl<L: Listener> InvokableListener<L::Event> for L {
    unsafe fn invoke(&self, event: &L::Event, recorder: &mut CommandsRecorder) -> SystemResult {
        unsafe { Listener::invoke(self, event, recorder) }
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

            listeners.remove(&(self as Rc<dyn InvokableListener<L::Event>>));
        }
    }
}

/// holds `Listeners<E>`'s
type ActiveSystems = BTreeMap<TypeId, Box<dyn Any>>;

const INVALID_SYSTEMS_MSG: &str = "invalid ActiveSystems state";

struct Listeners<E> {
    inner: Vec<(i32, Rc<dyn InvokableListener<E>>)>,
}

impl<E> Listeners<E> {
    fn with(order: i32, listener: Rc<dyn InvokableListener<E>>) -> Self {
        Self {
            inner: vec![(order, listener)],
        }
    }

    fn add(&mut self, order: i32, listener: Rc<dyn InvokableListener<E>>) {
        let (Ok(idx) | Err(idx)) = self.inner.binary_search_by_key(&order, |&(order, _)| order);
        self.inner.insert(idx, (order, listener));
    }

    fn remove(&mut self, listener: &Rc<dyn InvokableListener<E>>) {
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
    inner: slice::Iter<'a, (i32, Rc<dyn InvokableListener<E>>)>,
}

impl<'a, E> Iterator for ListenersIter<'a, E> {
    type Item = &'a dyn InvokableListener<E>;
    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|(_, listener)| listener.deref())
    }
}
