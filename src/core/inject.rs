use crate::core::{
    execution::FrameFn,
    resources::Resources,
    systems::{IntoSystem, Listener, System, SystemResult},
};
use std::{
    any::TypeId,
    marker::PhantomData,
    ops::{Deref, DerefMut},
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
    F: Fn(&E) -> SystemResult + 'static,
    E: 'static,
{
    type Event = E;

    unsafe fn invoke(&self, event: &Self::Event) -> SystemResult {
        self.0(event)
    }
}
const fn check_borrows<const N: usize>(ids: [TypeId; N]) {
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

impl<F, E> IntoSystem<fn(&E) -> SystemResult> for F
where
    F: Fn(&E) -> SystemResult + 'static,
    E: 'static,
{
    fn into_system(self, _: &Resources) -> System {
        let listener = FnListener::new(self);
        System::from_listener(listener)
    }
}

impl<F> FrameFn for F
where
    F: Fn() -> SystemResult + 'static,
{
    type Prepared = F;

    fn prepare(self, _: &Resources) -> Self::Prepared {
        self
    }

    unsafe fn run(prepared: &Self::Prepared) -> SystemResult {
        prepared()
    }
}

macro_rules! impl_injected {
    ($($t:ident),+) => {
        impl<F, E, $($t),+> IntoSystem<fn(&E, $(Res<$t>),+) -> SystemResult> for F
        where
            F: Fn(&E, $(Res<$t>),+) -> SystemResult + 'static,
            E: 'static,
            $($t: 'static),+
        {
            #[allow(non_snake_case)]
            fn into_system(self, res: &Resources) -> System {
                const {
                    check_borrows([$(TypeId::of::<$t>()),+]);
                }

                $(let ${ concat(_, $t) } = res.get_or_panic();)+

                // SAFETY: provided resources must not be borrowed when listener invoked, so we can borrow them.
                // And check_borrows() checks that system not borrow resources twice
                let listener = FnListener::new(move |e: &E| {
                    self(
                        e,
                        $(Res(unsafe {${ concat(_, $t) }.get_mut()})),+
                    )
                });

                System::from_listener(listener)
            }
        }
    };
}

impl_injected!(R1);
impl_injected!(R1, R2);
impl_injected!(R1, R2, R3);
impl_injected!(R1, R2, R3, R4);
impl_injected!(R1, R2, R3, R4, R5);
impl_injected!(R1, R2, R3, R4, R5, R6);
impl_injected!(R1, R2, R3, R4, R5, R6, R7);
