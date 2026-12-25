mod locks;
mod threads;

use super::super::super::{multithreading, singletons};
use super::super::Build;

pub(super) const BUILDS: &[(&str, Build)] = &[
    ("AvoidSynchronizedAtMethodLevel", |_| {
        Box::new(locks::on_methods)
    }),
    ("AvoidSynchronizedStatement", |_| {
        Box::new(locks::statements)
    }),
    ("DoNotUseThreads", |_| Box::new(threads::used)),
    (
        "NonThreadSafeSingleton",
        singletons::unsafe_lazy_fields_with,
    ),
    ("OverridingThreadRun", |_| {
        Box::new(threads::overridden_runs)
    }),
    (
        "UnsynchronizedStaticFormatter",
        multithreading::static_formatters_with,
    ),
    ("UseConcurrentHashMap", |_| Box::new(locks::plain_maps)),
];
