use crate::core::{
    execution::{Commands, CommandsRecorder, FnCommand, FrameFn},
    resources::{ResCell, Resources},
    systems::{IntoSystem, Listener, System, SystemResult},
};
use std::{
    any::TypeId,
    marker::PhantomData,
    ops::{Deref, DerefMut},
    rc::Rc,
};

pub struct Res<'a, T>(&'a mut T);

impl<T> Deref for Res<'_, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        self.0
    }
}

impl<T> DerefMut for Res<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0
    }
}

struct FnListener<F, E>(F, PhantomData<E>);
impl<F, E> FnListener<F, E> {
    fn new(f: F) -> Self {
        Self(f, PhantomData)
    }
}

impl<F, E> Listener for FnListener<F, E>
where
    F: Fn(&E, &mut CommandsRecorder) -> SystemResult + 'static,
    E: 'static,
{
    type Event = E;

    unsafe fn invoke(&self, event: &Self::Event, recorder: &mut CommandsRecorder) -> SystemResult {
        self.0(event, recorder)
    }
}
const fn check_borrows<const N: usize>(ids: [TypeId; N]) {
    if N == 0 {
        return;
    }

    let mut i = 0;
    while i < N - 1 {
        let mut i2 = i + 1;
        while i2 < N {
            if ids[i] == ids[i2] {
                panic!("same type borrowed twice")
            }
            i2 += 1;
        }
        i += 1;
    }
}

macro_rules! impl_injected {
    ($($t:ident),*) => {
        impl<F, E, $($t),*> IntoSystem<fn(&E, $(Res<$t>),*) -> SystemResult> for F
        where
            F: Fn(&E, $(Res<$t>),*) -> SystemResult + 'static,
            E: 'static,
            $($t: 'static),*
        {
            #[allow(non_snake_case)]
            fn into_system(self, res: &Resources) -> System {
                const { check_borrows([$(TypeId::of::<$t>()),*]); }

                $(let $ { concat(_, $t) } = res.get_or_panic();)*

                // SAFETY: provided resources must not be borrowed when listener invoked, so we can borrow them.
                // And check_borrows() checks that system not borrow resources twice
                let listener = FnListener::new(move |event: &E, recorder: &mut CommandsRecorder| {
                    self(
                        event,
                        $(Res(unsafe {$ { concat(_, $t) }.get_mut()})),*
                    )
                });

                System::from_listener(listener)
            }
        }

        impl<F, E, $($t),*> IntoSystem<fn(&E, Commands, $(Res<$t>),*) -> SystemResult> for F
        where
            F: Fn(&E, Commands, $(Res<$t>),*) -> SystemResult + 'static,
            E: 'static,
            $($t: 'static),*
        {
            #[allow(non_snake_case)]
            fn into_system(self, res: &Resources) -> System {
                const { check_borrows([$(TypeId::of::<$t>()),*]); }

                $(let $ { concat(_, $t) } = res.get_or_panic();)*

                // SAFETY: provided resources must not be borrowed when listener invoked, so we can borrow them.
                // And check_borrows() checks that system not borrow resources twice
                let listener = FnListener::new(move |event: &E, recorder: &mut CommandsRecorder| {
                    self(
                        event,
                        Commands(recorder),
                        $(Res(unsafe {$ { concat(_, $t) }.get_mut()})),*
                    )
                });

                System::from_listener(listener)
            }
        }

        impl<F, $($t),*> FrameFn<fn($(Res<$t>),*) -> SystemResult> for F
        where
            F: Fn($(Res<$t>),*) -> SystemResult + 'static,
            $($t: 'static),*
        {
            type Prepared = (F, $(Rc<ResCell<$t>>),*);

            fn prepare(self, res: &Resources) -> Self::Prepared {
                const { check_borrows([$(TypeId::of::<$t>()),*]); }
                (self, $(res.get_or_panic::<$t>()),*)
            }

            #[allow(non_snake_case)]
            unsafe fn run(prepared: &Self::Prepared, recorder: &mut CommandsRecorder) -> SystemResult {
                let (fun, $($ { concat(_, $t) }),*) = prepared;
                fun(
                    $(Res(unsafe {$ { concat(_, $t) }.get_mut()})),*
                )
            }
        }

        impl<F, $($t),*> FrameFn<fn(Commands, $(Res<$t>),*) -> SystemResult> for F
        where
            F: Fn(Commands, $(Res<$t>),*) -> SystemResult + 'static,
            $($t: 'static),*
        {
            type Prepared = (F, $(Rc<ResCell<$t>>),*);

            fn prepare(self, res: &Resources) -> Self::Prepared {
                const { check_borrows([$(TypeId::of::<$t>()),*]); }
                (self, $(res.get_or_panic::<$t>()),*)
            }

            #[allow(non_snake_case)]
            unsafe fn run(prepared: &Self::Prepared, recorder: &mut CommandsRecorder) -> SystemResult {
                let (fun, $($ { concat(_, $t) }),*) = prepared;
                fun(
                    Commands(recorder),
                    $(Res(unsafe {$ { concat(_, $t) }.get_mut()})),*
                )
            }
        }

        impl<F, $($t),*> FnCommand<fn($(Res<$t>),*) -> SystemResult> for F
        where
            F: FnOnce($(Res<$t>),*) -> SystemResult + 'static,
            $($t: 'static),*
        {
            type Cache = ($(Rc<ResCell<$t>>),*);

            #[allow(clippy::unused_unit)]
            fn new_cache(res: &Resources) -> Self::Cache {
                const { check_borrows([$(TypeId::of::<$t>()),*]); }
                ($(res.get_or_panic::<$t>()),*)
            }

            #[allow(non_snake_case)]
            unsafe fn run(self, cache: &Self::Cache, recorder: &mut CommandsRecorder) -> SystemResult {
                let ($($ { concat(_, $t) }),*) = cache;
                self(
                    $(Res(unsafe {$ { concat(_, $t) }.get_mut()})),*
                )
            }
        }

        impl<F, $($t),*> FnCommand<fn(Commands, $(Res<$t>),*) -> SystemResult> for F
        where
            F: FnOnce(Commands, $(Res<$t>),*) -> SystemResult + 'static,
            $($t: 'static),*
        {
            type Cache = ($(Rc<ResCell<$t>>),*);

            #[allow(clippy::unused_unit)]
            fn new_cache(res: &Resources) -> Self::Cache {
                const { check_borrows([$(TypeId::of::<$t>()),*]); }
                ($(res.get_or_panic::<$t>()),*)
            }

            #[allow(non_snake_case)]
            unsafe fn run(self, cache: &Self::Cache, recorder: &mut CommandsRecorder) -> SystemResult {
                let ($($ { concat(_, $t) }),*) = cache;
                self(
                    Commands(recorder),
                    $(Res(unsafe {$ { concat(_, $t) }.get_mut()})),*
                )
            }
        }
    };
}

impl_injected!();
impl_injected!(R1);
impl_injected!(R1, R2);
impl_injected!(R1, R2, R3);
impl_injected!(R1, R2, R3, R4);
impl_injected!(R1, R2, R3, R4, R5);
impl_injected!(R1, R2, R3, R4, R5, R6);
impl_injected!(R1, R2, R3, R4, R5, R6, R7);
