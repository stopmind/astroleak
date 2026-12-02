use std::{
    any::{Any, TypeId},
    cell::UnsafeCell,
    collections::BTreeMap,
    rc::Rc,
};

pub(super) struct ResCell<R>(UnsafeCell<R>);

impl<R> ResCell<R> {
    fn new(inner: R) -> Self {
        ResCell(UnsafeCell::new(inner))
    }

    /// # Safety
    /// This resource must don't have other alive references.
    /// In current implementation this method must be called only when providing dependencies to systems.
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn get_mut(&self) -> &mut R {
        unsafe { self.0.as_mut_unchecked() }
    }
}

#[derive(Default)]
pub struct Resources {
    // stores ResCell<R>'s
    map: BTreeMap<TypeId, Rc<dyn Any>>,
}

impl Resources {
    pub(super) fn push<R: 'static>(&mut self, res: R) {
        self.map
            .insert(TypeId::of::<R>(), Rc::new(ResCell::new(res)));
    }

    pub(super) fn get<R: 'static>(&self) -> Option<Rc<ResCell<R>>> {
        self.map
            .get(&TypeId::of::<R>())
            .map(|t| t.clone().downcast().unwrap())
    }

    pub(super) fn get_or_panic<R: 'static>(&self) -> Rc<ResCell<R>> {
        let Some(res) = self.get() else {
            panic!("resource {} does not exist", std::any::type_name::<R>());
        };

        res
    }
}
