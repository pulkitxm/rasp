use std::sync::atomic::{AtomicBool, Ordering};

static IS_REFUSED: AtomicBool = AtomicBool::new(false);

pub(crate) const WAY_OUT: &str =
    "if you trust this project, let a task in rasp.toml start `rasp fmt` and use `rasp run`";

pub(crate) fn refuse() {
    let is_in_hook = std::env::var_os("RASP_HOOK").is_some_and(|hook| !hook.is_empty());
    if !is_in_hook && !crate::pipeline::is_inside_a_run() {
        IS_REFUSED.store(true, Ordering::Relaxed);
    }
}

pub(crate) fn is_refused() -> bool {
    IS_REFUSED.load(Ordering::Relaxed)
}
