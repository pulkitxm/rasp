use std::cell::{Cell, RefCell};
use std::fmt;
use std::time::{Duration, Instant};

const STEPS_PER_LOOK: u32 = 256;

thread_local! {
    static CLOCK: Cell<Clock> = const { Cell::new(Clock::OFF) };
    static PLACE: RefCell<String> = const { RefCell::new(String::new()) };
}

#[derive(Debug, Clone, Copy)]
struct Clock {
    time: Option<Duration>,
    end: Option<Instant>,
    steps: u32,
    over: bool,
}

impl Clock {
    const OFF: Self = Self {
        time: None,
        end: None,
        steps: 0,
        over: false,
    };

    fn start(time: Option<Duration>) -> Self {
        Self {
            time,
            end: time.and_then(|time| Instant::now().checked_add(time)),
            ..Self::OFF
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exceeded {
    pub path: String,
}

impl fmt::Display for Exceeded {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            formatter.write_str("the time limit is over")
        } else {
            write!(formatter, "the time limit is over in {}", self.path)
        }
    }
}

impl std::error::Error for Exceeded {}

pub fn within<T>(time_per_file: Option<Duration>, work: impl FnOnce() -> T) -> Result<T, Exceeded> {
    let outer = CLOCK.replace(Clock::start(time_per_file));
    let place = PLACE.replace(String::new());
    let output = work();
    let over = CLOCK.replace(outer).over;
    let path = PLACE.replace(place);
    if over {
        Err(Exceeded { path })
    } else {
        Ok(output)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Shared(Clock);

impl Shared {
    pub(crate) fn here() -> Self {
        Self(CLOCK.get())
    }

    pub(crate) fn run<T>(self, work: impl FnOnce() -> T) -> (T, Self) {
        CLOCK.set(self.0);
        (work(), Self::here())
    }

    pub(crate) fn resume(self) {
        CLOCK.set(self.0);
    }
}

pub(crate) fn at(path: &str) {
    if CLOCK.get().end.is_none() {
        return;
    }
    let is_over = look();
    PLACE.with_borrow_mut(|place| {
        if place.is_empty() || (!is_over && place != path) {
            path.clone_into(place);
            if !is_over {
                CLOCK.set(Clock::start(CLOCK.get().time));
            }
        }
    });
}

pub(crate) fn step() -> bool {
    let mut clock = CLOCK.get();
    let Some(end) = clock.end.filter(|_| !clock.over) else {
        return clock.over;
    };
    clock.steps += 1;
    if clock.steps >= STEPS_PER_LOOK {
        clock.steps = 0;
        clock.over = Instant::now() >= end;
    }
    CLOCK.set(clock);
    clock.over
}

pub(crate) fn look() -> bool {
    let mut clock = CLOCK.get();
    if let Some(end) = clock.end.filter(|_| !clock.over) {
        clock.steps = 0;
        clock.over = Instant::now() >= end;
        CLOCK.set(clock);
    }
    clock.over
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_without_a_limit_ends_by_itself() {
        assert_eq!(within(None, || (0..1000).any(|_| step())), Ok(false));
        assert!(!step() && !look());
    }

    #[test]
    fn work_over_the_limit_names_its_file() {
        let result = within(Some(Duration::ZERO), || {
            at("a/slow.tf");
            while !step() {}
            at("b/other.tf");
        });
        let path = "a/slow.tf".to_owned();
        assert_eq!(result, Err(Exceeded { path }));
        assert!(!step());
    }

    #[test]
    fn each_file_has_its_own_time() {
        let result = within(Some(Duration::from_millis(400)), || {
            for path in ["a.tf", "b.tf", "c.tf"] {
                at(path);
                std::thread::sleep(Duration::from_millis(200));
                assert!(!look());
            }
            std::thread::sleep(Duration::from_millis(400));
            at("d.tf");
        });
        let path = "c.tf".to_owned();
        assert_eq!(result, Err(Exceeded { path }));
    }

    #[test]
    fn another_thread_shares_the_limit() {
        let result = within(Some(Duration::ZERO), || {
            let shared = Shared::here();
            let thread = std::thread::spawn(move || shared.run(look));
            if let Ok((over, shared)) = thread.join() {
                assert!(over);
                shared.resume();
            }
        });
        assert!(result.is_err());
    }

    #[test]
    fn an_inner_limit_ends_before_the_outer_one() {
        let outer = within(Some(Duration::from_mins(1)), || {
            let inner = within(Some(Duration::ZERO), look);
            (inner.is_err(), look())
        });
        assert_eq!(outer, Ok((true, false)));
    }
}
