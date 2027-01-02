use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Does {
    Look,
    Move,
}

struct Names {
    now: Mutex<(usize, Does)>,
    free: Condvar,
}

static NAMES: Names = Names::new();

struct Turn<'a>(&'a Names);

impl Names {
    const fn new() -> Self {
        Self {
            now: Mutex::new((0, Does::Look)),
            free: Condvar::new(),
        }
    }

    fn now(&self) -> MutexGuard<'_, (usize, Does)> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn turn(&self, does: Does) -> Turn<'_> {
        let is_taken = |now: &mut (usize, Does)| now.0 > 0 && now.1 != does;
        let free = self.free.wait_while(self.now(), is_taken);
        let mut now = free.unwrap_or_else(PoisonError::into_inner);
        *now = (now.0 + 1, does);
        Turn(self)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut now = self.0.now();
        now.0 -= 1;
        if now.0 == 0 {
            self.0.free.notify_all();
        }
    }
}

pub(crate) fn moving<T>(act: impl FnOnce() -> T) -> T {
    let _turn = NAMES.turn(Does::Move);
    act()
}

pub(crate) fn while_nothing_moves<T>(look: impl FnOnce() -> T) -> T {
    let _turn = NAMES.turn(Does::Look);
    look()
}

pub fn while_names_stay<T>(list: impl FnOnce() -> T) -> T {
    if cfg!(windows) {
        while_nothing_moves(list)
    } else {
        list()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::thread;
    use std::time::Duration;

    use super::*;

    const SOON: Duration = Duration::from_millis(200);
    const LONG: Duration = Duration::from_secs(20);

    fn starts_beside(first: fn(&dyn Fn()), second: fn(&dyn Fn()), patience: Duration) -> bool {
        let (ready, is_ready) = channel();
        let (started, has_started) = channel();
        let (leave, may_leave) = channel::<()>();
        let held = thread::spawn(move || {
            first(&|| {
                ready.send(()).unwrap();
                _ = may_leave.recv();
            });
        });
        is_ready.recv().unwrap();
        let other = thread::spawn(move || second(&|| started.send(()).unwrap()));
        let is_beside = has_started.recv_timeout(patience).is_ok();
        drop(leave);
        if !is_beside {
            has_started.recv_timeout(LONG).unwrap();
        }
        held.join().unwrap();
        other.join().unwrap();
        is_beside
    }

    #[test]
    fn looks_run_side_by_side_and_never_beside_a_move() {
        let look: fn(&dyn Fn()) = |act| while_nothing_moves(act);
        let go: fn(&dyn Fn()) = |act| moving(act);
        assert!(starts_beside(look, look, LONG), "two looks");
        assert!(starts_beside(go, go, LONG), "two moves");
        assert!(!starts_beside(look, go, SOON), "a move beside a look");
        assert!(!starts_beside(go, look, SOON), "a look beside a move");
    }
}
