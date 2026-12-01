use std::{
    any::{Any, TypeId},
    cell::{RefCell, UnsafeCell},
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
        self.0.as_mut_unchecked()
    }
}

#[derive(Default)]
pub(super) struct Resources {
    // stores ResCell<R>'s
    map: BTreeMap<TypeId, Rc<dyn Any>>,
}

impl Resources {
    pub fn push<R: 'static>(&mut self, res: R) {
        self.map
            .insert(TypeId::of::<R>(), Rc::new(RefCell::new(res)));
    }

    pub fn get<R: 'static>(&self) -> Option<Rc<ResCell<R>>> {
        self.map
            .get(&TypeId::of::<R>())
            .and_then(|t| t.clone().downcast().ok())
    }
}
