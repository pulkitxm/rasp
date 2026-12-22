mod conditionals;
mod singletons;

use super::{File, Violation, dataflow};
use crate::ast::Id;

pub trait Bindings {
    fn declaration(&self, reference: Id) -> Option<Id>;
    fn is_collection(&self, ty: Id) -> bool;
    fn is_exhaustive(&self, switch: Id) -> bool;
    fn is_on_this(&self, call: Id) -> bool;
    fn condition(&self, expression: Id) -> Option<bool>;
}

pub fn check(file: &File<'_>, names: &dyn Bindings, found: &mut Vec<Violation>) {
    dataflow::check(file, names, found);
    conditionals::null_checks_with_instanceof(file, names, found);
    singletons::double_checked_locking(file, names, found);
    singletons::new_instances(file, names, found);
    singletons::unsafe_lazy_fields(file, names, found);
}
