use std::thread::{Builder, Scope, ScopedJoinHandle};

pub(super) enum Beside<'scope, T> {
    Runs(ScopedJoinHandle<'scope, T>),
    Done(T),
}

impl<'scope, T: Send + 'scope> Beside<'scope, T> {
    pub(super) fn start(
        scope: &'scope Scope<'scope, '_>,
        is_short: bool,
        work: impl Fn() -> T + Send + Copy + 'scope,
    ) -> Self {
        if is_short {
            return Self::Done(work());
        }
        Builder::new()
            .spawn_scoped(scope, work)
            .map_or_else(|_| Self::Done(work()), Self::Runs)
    }

    pub(super) fn finish(self) -> T {
        match self {
            Self::Runs(thread) => thread
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            Self::Done(done) => done,
        }
    }
}
