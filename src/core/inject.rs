#![allow(future_incompatible)]

use crate::core::{
    execution::{Command, Commands},
    resources::{ResCell, Resources},
    systems::{Listener, System, SystemResult},
};
use std::{
    any::TypeId,
    marker::PhantomData,
    mem,
    mem::MaybeUninit,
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

pub trait IntoSystemResult {
    fn into_system_result(self) -> SystemResult;
}

impl IntoSystemResult for () {
    fn into_system_result(self) -> SystemResult {
        Ok(())
    }
}

impl IntoSystemResult for SystemResult {
    fn into_system_result(self) -> SystemResult {
        self
    }
}

pub trait SystemArg {
    type Value<'c, 'r, 'g: 'r, 's>;
    type Cache: 'static;
    type Borrow: 'static;

    fn make_cache(res: &Resources) -> Self::Cache;
    unsafe fn get<'c, 'r, 'g: 'r, 's>(
        cache: &'c Self::Cache,
        commands: &mut MaybeUninit<Commands<'r, 'g, 's>>,
    ) -> Self::Value<'c, 'r, 'g, 's>;
}

impl<R: 'static> SystemArg for Res<'_, R> {
    type Value<'c, 'r, 'g: 'r, 's> = Res<'c, R>;
    type Cache = Rc<ResCell<R>>;
    type Borrow = R;

    fn make_cache(res: &Resources) -> Self::Cache {
        res.get_or_panic()
    }

    unsafe fn get<'c, 'r, 'g: 'r, 's>(
        cache: &'c Self::Cache,
        _: &mut MaybeUninit<Commands<'r, 'g, 's>>,
    ) -> Self::Value<'c, 'r, 'g, 's> {
        Res(unsafe { cache.get_mut() })
    }
}

impl SystemArg for Commands<'_, '_, '_> {
    type Value<'c, 'r, 'g: 'r, 's> = Commands<'r, 'g, 's>;
    type Cache = ();
    type Borrow = Commands<'static, 'static, 'static>;

    fn make_cache(_res: &Resources) -> Self::Cache {}
    unsafe fn get<'c, 'r, 'g: 'r, 's>(
        _: &'c Self::Cache,
        commands: &mut MaybeUninit<Commands<'r, 'g, 's>>,
    ) -> Self::Value<'c, 'r, 'g, 's> {
        let commands = mem::replace(commands, MaybeUninit::uninit());
        unsafe { commands.assume_init() }
    }
}

pub trait SystemArgsTuple {
    type Cache: 'static;
    type Value<'c, 'r, 'g: 'r, 's>;

    fn make_cache(res: &Resources) -> Self::Cache;
    unsafe fn get<'c, 'r, 'g: 'r, 's>(
        cache: &'c Self::Cache,
        commands: Commands<'r, 'g, 's>,
    ) -> Self::Value<'c, 'r, 'g, 's>;
}

macro_rules! impl_injected {
    ($($t:ident),*) => {
        #[allow(clippy::unused_unit)]
        impl<$($t: SystemArg),*> SystemArgsTuple for ($($t),*)
        {
            type Cache = ($(<$t as SystemArg>::Cache),*);
            type Value<'c, 'r, 'g: 'r, 's> = ($(<$t as SystemArg>::Value<'c, 'r, 'g, 's>),*);

            fn make_cache(res: &Resources) -> Self::Cache {
                const { check_borrows([$(TypeId::of::<<$t as SystemArg>::Borrow>()),*]); }
                ($(<$t as SystemArg>::make_cache(res)),*)
            }

            #[allow(non_snake_case)]
            unsafe fn get<'c, 'r, 'g: 'r, 's>(cache: &'c Self::Cache, commands: Commands<'r, 'g, 's>) -> Self::Value<'c, 'r, 'g, 's> {
                let mut commands = MaybeUninit::new(commands);
                let ($($ { concat(_, $t) }),*) = cache;

                unsafe {(
                    $(<$t as SystemArg>::get($ { concat(_, $t) }, &mut commands)),*
                )}
            }
        }

        impl<F, R: IntoSystemResult, $($t: SystemArg),*> System<fn($($t),*) -> R> for F
        where
            F: Fn($($t),*) -> R,
            F: for<'a> Fn($(<$t as SystemArg>::Value<'_, 'a, 'a, '_>),*) -> R,
        {
            type Args = ($($t),*);
            type Event = ();

            #[allow(non_snake_case)]
            fn call<'r, 'g: 'r>(&self, _: &(), args: <Self::Args as SystemArgsTuple>::Value<'_, 'r, 'g, '_>) -> SystemResult {
                // fuck you, compiler
                #[allow(clippy::useless_transmute)]
                let args: <Self::Args as SystemArgsTuple>::Value<'_, 'g, 'g, '_> = unsafe { mem::transmute(args) };
                let ($($ { concat(_, $t) }),*) = args;
                self($($ { concat(_, $t) }),*).into_system_result()
            }
        }

        impl<F, R: IntoSystemResult, E, $($t: SystemArg),*> System<fn(&E, $($t),*) -> R> for F
        where
            F: Fn(&E, $($t),*) -> R,
            F: for<'a> Fn(&E, $(<$t as SystemArg>::Value<'_, 'a, 'a, '_>),*) -> R,
        {
            type Args = ($($t),*);
            type Event = E;

            #[allow(non_snake_case)]
            fn call<'r, 'g: 'r>(&self, event: &E, args: <Self::Args as SystemArgsTuple>::Value<'_, 'r, 'g, '_>) -> SystemResult {
                // fuck you, compiler
                #[allow(clippy::useless_transmute)]
                let args: <Self::Args as SystemArgsTuple>::Value<'_, 'g, 'g, '_> = unsafe { mem::transmute(args) };
                let ($($ { concat(_, $t) }),*) = args;
                self(event, $($ { concat(_, $t) }),*).into_system_result()
            }
        }

        impl<F, R: IntoSystemResult, $($t: SystemArg),*> Command<fn($($t),*) -> R> for F
        where
            F: FnOnce($($t),*) -> R,
            F: for<'a> FnOnce($(<$t as SystemArg>::Value<'_, 'a, 'a, '_>),*) -> R,
        {
            type Args = ($($t),*);

            #[allow(non_snake_case)]
            fn call<'r, 'g: 'r>(self, args: <Self::Args as SystemArgsTuple>::Value<'_, 'r, 'g, '_>) -> SystemResult {
                // fuck you, compiler
                #[allow(clippy::useless_transmute)]
                let args: <Self::Args as SystemArgsTuple>::Value<'_, 'g, 'g, '_> = unsafe { mem::transmute(args) };
                let ($($ { concat(_, $t) }),*) = args;
                self($($ { concat(_, $t) }),*).into_system_result()
            }
        }
    };
}

impl_injected!();
impl_injected!(A1);
impl_injected!(A1, A);
impl_injected!(A1, A, A3);
impl_injected!(A1, A, A3, A4);
impl_injected!(A1, A, A3, A4, A5);
impl_injected!(A1, A, A3, A4, A5, A6);
impl_injected!(A1, A, A3, A4, A5, A6, A8);
impl_injected!(A1, A, A3, A4, A5, A6, A8, A9);
