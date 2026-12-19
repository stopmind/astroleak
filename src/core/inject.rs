use crate::core::{
    execution::{Command, Commands},
    resources::{ResCell, Resources},
    systems::{System, SystemResult},
};
use std::{
    any::TypeId,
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
    type Value<'c>;
    type Cache: 'static;
    type Borrow: 'static;

    fn make_cache(res: &Resources) -> Self::Cache;
    unsafe fn get<'c>(
        cache: &'c Self::Cache,
        commands: &mut MaybeUninit<Commands<'c>>,
    ) -> Self::Value<'c>;
}

impl<R: 'static> SystemArg for Res<'_, R> {
    type Value<'c> = Res<'c, R>;
    type Cache = Rc<ResCell<R>>;
    type Borrow = R;

    fn make_cache(res: &Resources) -> Self::Cache {
        res.get_or_panic()
    }

    unsafe fn get<'c>(
        cache: &'c Self::Cache,
        _: &mut MaybeUninit<Commands<'c>>,
    ) -> Self::Value<'c> {
        Res(unsafe { cache.get_mut() })
    }
}

impl SystemArg for Commands<'_> {
    type Value<'c> = Commands<'c>;
    type Cache = ();
    type Borrow = Commands<'static>;

    fn make_cache(_res: &Resources) -> Self::Cache {}
    unsafe fn get<'c>(
        _: &'c Self::Cache,
        commands: &mut MaybeUninit<Commands<'c>>,
    ) -> Self::Value<'c> {
        let commands = mem::replace(commands, MaybeUninit::uninit());
        unsafe { commands.assume_init() }
    }
}

pub trait SystemArgsTuple {
    type Cache: 'static;
    type Value<'c>;

    fn make_cache(res: &Resources) -> Self::Cache;
    unsafe fn get<'c>(cache: &'c Self::Cache, commands: Commands<'c>) -> Self::Value<'c>;
}

macro_rules! impl_injected {
    ($($t:ident),*) => {
        #[allow(unused, clippy::unused_unit)]
        impl<$($t: SystemArg),*> SystemArgsTuple for ($($t),*)
        {
            type Cache = ($(<$t as SystemArg>::Cache),*);
            type Value<'c> = ($(<$t as SystemArg>::Value<'c>),*);

            fn make_cache(res: &Resources) -> Self::Cache {
                const { check_borrows([$(TypeId::of::<<$t as SystemArg>::Borrow>()),*]); }
                ($(<$t as SystemArg>::make_cache(res)),*)
            }

            #[allow(non_snake_case)]
            unsafe fn get<'c>(cache: &'c Self::Cache, commands: Commands<'c>) -> Self::Value<'c> {
                let mut commands = MaybeUninit::new(commands);
                let ($($ { concat(_, $t) }),*) = cache;

                unsafe {(
                    $(<$t as SystemArg>::get($ { concat(_, $t) }, &mut commands)),*
                )}
            }
        }

        #[allow(unused_parens)]
        impl<F, R: IntoSystemResult, $($t: SystemArg),*> System<fn($($t),*) -> R> for F
        where
            F: Fn($($t),*) -> R,
            F: for<'a> Fn($(<$t as SystemArg>::Value<'a>),*) -> R,
        {
            type Args = ($($t),*);
            type Event = ();

            #[allow(non_snake_case)]
            fn call(&self, _: &(), args: <Self::Args as SystemArgsTuple>::Value<'_>) -> SystemResult {
                let ($($ { concat(_, $t) }),*) = args;
                self($($ { concat(_, $t) }),*).into_system_result()
            }
        }

        #[allow(unused_parens)]
        impl<F, R: IntoSystemResult, E, $($t: SystemArg),*> System<fn(&E, $($t),*) -> R> for F
        where
            F: Fn(&E, $($t),*) -> R,
            F: for<'a> Fn(&E, $(<$t as SystemArg>::Value<'a>),*) -> R,
        {
            type Args = ($($t),*);
            type Event = E;

            #[allow(non_snake_case)]
            fn call(&self, event: &E, args: <Self::Args as SystemArgsTuple>::Value<'_>) -> SystemResult {
                let ($($ { concat(_, $t) }),*) = args;
                self(event, $($ { concat(_, $t) }),*).into_system_result()
            }
        }

        #[allow(unused_parens)]
        impl<F, R: IntoSystemResult, $($t: SystemArg),*> Command<fn($($t),*) -> R> for F
        where
            F: FnOnce($($t),*) -> R,
            F: for<'a> FnOnce($(<$t as SystemArg>::Value<'a>),*) -> R,
        {
            type Args = ($($t),*);

            #[allow(non_snake_case)]
            fn call(self, args: <Self::Args as SystemArgsTuple>::Value<'_>) -> SystemResult {
                let ($($ { concat(_, $t) }),*) = args;
                self($($ { concat(_, $t) }),*).into_system_result()
            }
        }
    };
}

impl_injected!();
impl_injected!(A1);
impl_injected!(A1, A2);
impl_injected!(A1, A2, A3);
impl_injected!(A1, A2, A3, A4);
impl_injected!(A1, A2, A3, A4, A5);
impl_injected!(A1, A2, A3, A4, A5, A6);
impl_injected!(A1, A2, A3, A4, A5, A6, A8);
impl_injected!(A1, A2, A3, A4, A5, A6, A8, A9);
