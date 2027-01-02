use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use rasp_write::watched_time;

const STEPS_PER_LOOK: u32 = 256;
const BYTES_PER_HELPER: usize = 1_000_000;
pub(crate) const BYTES_PER_FILE: usize = 10_000;
const ITEMS_PER_GRAB: usize = 4;

static HELPERS: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static CLOCK: Cell<Clock> = const { Cell::new(Clock::OFF) };
    static PLACE: RefCell<String> = const { RefCell::new(String::new()) };
    static LEFT: RefCell<HashMap<String, Duration>> = RefCell::default();
}

#[derive(Debug, Clone, Copy)]
struct Clock {
    time: Option<Duration>,
    end: Option<Duration>,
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
            end: time.and_then(|time| watched_time().checked_add(time)),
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
    let left = LEFT.take();
    let output = work();
    _ = LEFT.replace(left);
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
    let Some(end) = CLOCK.get().end else {
        return;
    };
    if look() {
        return;
    }
    PLACE.with_borrow_mut(|place| {
        if place == path {
            return;
        }
        let time = CLOCK.get().time;
        let rest = end.saturating_sub(watched_time());
        let rest = LEFT.with_borrow_mut(|left| {
            _ = left.insert(std::mem::take(place), rest);
            left.get(path).copied().or(time)
        });
        CLOCK.set(Clock {
            time,
            ..Clock::start(rest)
        });
        path.clone_into(place);
    });
}

pub(crate) fn place() -> String {
    PLACE.with_borrow(Clone::clone)
}

struct Helpers(usize);

impl Helpers {
    fn hire(bytes: usize) -> Self {
        let wanted = bytes.checked_div(BYTES_PER_HELPER).unwrap_or(0);
        let cores = std::thread::available_parallelism().map_or(1, NonZero::get);
        let free = |busy| wanted.min(cores.saturating_sub(busy + 1));
        let order = Ordering::Relaxed;
        let busy = HELPERS.try_update(order, order, |busy| Some(busy + free(busy)));
        Self(busy.map_or(0, free))
    }
}

impl Drop for Helpers {
    fn drop(&mut self) {
        HELPERS.fetch_sub(self.0, Ordering::Relaxed);
    }
}

struct Share<R> {
    done: Vec<(usize, R)>,
    left: HashMap<String, Duration>,
    over: Option<(usize, String)>,
}

struct Spread<'a, T, P, W> {
    items: &'a [T],
    path: P,
    work: W,
    clock: Clock,
    left: HashMap<String, Duration>,
    next: AtomicUsize,
    over: AtomicBool,
}

impl<'a, T, R, P: Fn(&'a T) -> &'a str, W: Fn(usize, &'a T) -> R> Spread<'a, T, P, W> {
    fn share(&self) -> Share<R> {
        let mut share = Share {
            done: Vec::new(),
            left: HashMap::new(),
            over: None,
        };
        loop {
            let start = self.next.fetch_add(ITEMS_PER_GRAB, Ordering::Relaxed);
            let grabbed = self.items.iter().enumerate().skip(start);
            let before = share.done.len();
            for (index, item) in grabbed.take(ITEMS_PER_GRAB) {
                let output = self.one(index, item, &mut share);
                share.done.push((index, output));
            }
            if share.done.len() == before {
                share.left.extend(LEFT.take());
                return share;
            }
        }
    }

    fn one(&self, index: usize, item: &'a T, share: &mut Share<R>) -> R {
        let path = (self.path)(item);
        let is_over = self.over.load(Ordering::Relaxed);
        if is_over || self.clock.end.is_none() {
            CLOCK.set(Clock {
                over: is_over,
                ..self.clock
            });
            return (self.work)(index, item);
        }
        PLACE.set(path.to_owned());
        let rest = self.left.get(path).copied().or(self.clock.time);
        CLOCK.set(Clock {
            time: self.clock.time,
            ..Clock::start(rest)
        });
        let output = (self.work)(index, item);
        let place = PLACE.take();
        if look() {
            self.over.store(true, Ordering::Relaxed);
            share.over = share.over.take().or(Some((index, place)));
        } else if let Some(end) = CLOCK.get().end {
            let rest = end.saturating_sub(watched_time());
            _ = share.left.insert(place, rest);
        }
        output
    }
}

pub(crate) fn spread<'a, T: Sync, R: Send>(
    bytes: usize,
    items: &'a [T],
    path: impl Fn(&'a T) -> &'a str + Sync,
    work: impl Fn(usize, &'a T) -> R + Sync,
) -> Vec<R> {
    let helpers = Helpers::hire(bytes);
    spread_over(helpers.0, items, path, work)
}

fn spread_over<'a, T: Sync, R: Send>(
    helpers: usize,
    items: &'a [T],
    path: impl Fn(&'a T) -> &'a str + Sync,
    work: impl Fn(usize, &'a T) -> R + Sync,
) -> Vec<R> {
    at("");
    if helpers == 0 {
        let one = |(index, item): (usize, &'a T)| {
            at(path(item));
            work(index, item)
        };
        let done = items.iter().enumerate().map(one).collect();
        at("");
        return done;
    }
    let is_over = look();
    let spread = Spread {
        items,
        path,
        work,
        clock: CLOCK.get(),
        left: LEFT.take(),
        next: AtomicUsize::new(0),
        over: AtomicBool::new(is_over),
    };
    let place = PLACE.take();
    let own = CLOCK
        .get()
        .end
        .map(|end| end.saturating_sub(watched_time()));
    let mut shares = std::thread::scope(|scope| {
        let hire = |_| {
            let builder = std::thread::Builder::new();
            let share = rasp_crash::carried(|| spread.share());
            builder.spawn_scoped(scope, share).ok()
        };
        let threads: Vec<_> = (0..helpers).filter_map(hire).collect();
        let mut shares = vec![spread.share()];
        for thread in threads {
            match thread.join() {
                Ok(share) => shares.push(share),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        shares
    });
    let mut left = spread.left;
    for share in &mut shares {
        left.extend(share.left.drain());
    }
    let first = shares
        .iter_mut()
        .filter_map(|share| share.over.take())
        .min();
    CLOCK.set(Clock {
        time: spread.clock.time,
        over: spread.clock.over || first.is_some(),
        ..Clock::start(own)
    });
    PLACE.set(first.map_or(place, |(_, place)| place));
    LEFT.set(left);
    let mut done: Vec<(usize, R)> = shares.into_iter().flat_map(|share| share.done).collect();
    done.sort_unstable_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, output)| output).collect()
}

pub(crate) fn discard<T: Send>(bytes: usize, mut items: Vec<T>) {
    let helpers = Helpers::hire(bytes);
    let size = items.len().div_ceil(helpers.0 + 1);
    std::thread::scope(|scope| {
        for _ in 0..helpers.0 {
            let rest = items.split_off(items.len().saturating_sub(size));
            _ = std::thread::Builder::new().spawn_scoped(scope, || drop(rest));
        }
        drop(items);
    });
}

pub(crate) fn wait<T>(work: impl FnOnce() -> T) -> T {
    let start = watched_time();
    let output = work();
    let mut clock = CLOCK.get();
    let later = |end: Duration| end.checked_add(watched_time().saturating_sub(start));
    clock.end = clock.end.and_then(later);
    CLOCK.set(clock);
    output
}

pub(crate) fn alone<T>(work: impl FnOnce() -> T) -> T {
    wait(|| {
        let outer = CLOCK.get();
        CLOCK.set(Clock::start(outer.time));
        let output = work();
        CLOCK.set(outer);
        output
    })
}

pub(crate) fn stop() {
    let clock = CLOCK.get();
    CLOCK.set(Clock {
        over: clock.end.is_some(),
        ..clock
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
        clock.over = watched_time() >= end;
    }
    CLOCK.set(clock);
    clock.over
}

pub(crate) fn look() -> bool {
    let mut clock = CLOCK.get();
    if let Some(end) = clock.end.filter(|_| !clock.over) {
        clock.steps = 0;
        clock.over = watched_time() >= end;
        CLOCK.set(clock);
    }
    clock.over
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spend(time: Duration) {
        let end = watched_time() + time;
        while watched_time() < end {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn at_some_pace<T: PartialEq + fmt::Debug>(expected: &T, run: impl Fn(u64) -> T) {
        let mut results = Vec::new();
        for pace in [1, 4, 16, 64] {
            let result = run(pace);
            if result == *expected {
                return;
            }
            results.push(result);
        }
        panic!("{results:?} are not {expected:?}");
    }

    fn over<T>(path: &str) -> Result<T, Exceeded> {
        let path = path.to_owned();
        Err(Exceeded { path })
    }

    #[test]
    fn work_without_a_limit_ends_by_itself() {
        assert_eq!(within(None, || (0..1000).any(|_| step())), Ok(false));
        assert!(!step() && !look());
    }

    #[test]
    fn work_over_the_limit_names_its_file() {
        at_some_pace(&over("a/slow.tf"), |pace| {
            within(Some(Duration::from_millis(50 * pace)), || {
                at("a/slow.tf");
                while !step() {}
                at("b/other.tf");
            })
        });
        assert!(!step());
    }

    #[test]
    fn each_file_has_its_own_time() {
        at_some_pace(&([false; 3], over("c.tf")), |pace| {
            let mut early = [true; 3];
            let result = within(Some(Duration::from_millis(400 * pace)), || {
                for (early, path) in early.iter_mut().zip(["a.tf", "b.tf", "c.tf"]) {
                    at(path);
                    spend(Duration::from_millis(200 * pace));
                    *early = look();
                }
                spend(Duration::from_millis(400 * pace));
                at("d.tf");
            });
            (early, result)
        });
    }

    #[test]
    fn a_file_keeps_the_time_it_used() {
        let mut turns = 0;
        let result = within(Some(Duration::from_millis(300)), || {
            while turns < 100 && !look() {
                at(["a.tf", "b.tf"][turns % 2]);
                spend(Duration::from_millis(50));
                turns += 1;
            }
        });
        assert!(result.is_err() && turns < 20, "{turns}");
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

    fn numbers() -> Vec<String> {
        (0..1000).map(|number| format!("{number}.proto")).collect()
    }

    #[test]
    fn spread_work_keeps_its_order() {
        for time in [None, Some(Duration::from_mins(1))] {
            let output = within(time, || {
                spread_over(
                    3,
                    &numbers(),
                    |path| path,
                    |index, path| format!("{index} {path}"),
                )
            });
            let expected = numbers().into_iter().enumerate();
            let expected = expected.map(|(index, path)| format!("{index} {path}"));
            assert_eq!(output, Ok(expected.collect::<Vec<_>>()));
        }
    }

    #[test]
    fn spread_work_names_the_file_over_the_limit() {
        at_some_pace(&over("700.proto"), |pace| {
            within(Some(Duration::from_millis(500 * pace)), || {
                let output = spread_over(
                    3,
                    &numbers(),
                    |path| path,
                    |index, _| while index == 700 && !step() {},
                );
                assert_eq!(output.len(), 1000);
            })
        });
    }

    #[test]
    fn time_that_ends_between_two_files_names_neither() {
        for (before, helpers) in [(0, 0), (1000, 0), (1000, 3)] {
            let files = numbers();
            at_some_pace(&over(""), |pace| {
                within(Some(Duration::from_millis(200 * pace)), || {
                    spread_over(helpers, files.split_at(before).0, |path| path, |_, _| ());
                    spend(Duration::from_millis(300 * pace));
                    at("innocent.proto");
                    spread_over(helpers, &files, |path| path, |_, _| ());
                })
            });
        }
    }

    #[test]
    fn spread_work_never_forgets_that_the_time_was_over() {
        let files = numbers();
        let files = files.split_at(64).0;
        for round in 0..2000 {
            let time = Duration::from_micros(round % 60);
            let result = within(Some(time), || {
                spread_over(1, files, |path| path, |_, _| look())
            });
            if let Ok(were_over) = result {
                assert!(!were_over.contains(&true), "{round}");
            }
        }
    }

    #[test]
    fn a_file_keeps_the_time_it_used_before_the_work_is_spread() {
        let files = numbers();
        at_some_pace(&over("3.proto"), |pace| {
            let part = Duration::from_millis(250 * pace);
            let slow = |index, _: &String| {
                if index == 3 {
                    spend(part);
                }
            };
            within(Some(Duration::from_millis(400 * pace)), || {
                at("3.proto");
                spend(part);
                spread_over(3, &files, |path| path, slow);
            })
        });
    }

    #[test]
    fn spread_work_starts_with_the_time_that_is_left() {
        let files = numbers();
        let all_over = Cell::new(false);
        let result = within(Some(Duration::from_millis(100)), || {
            spend(Duration::from_millis(150));
            let over = spread_over(3, &files, |path| path, |_, _| look());
            all_over.set(!over.contains(&false));
        });
        assert_eq!(
            result,
            Err(Exceeded {
                path: String::new()
            })
        );
        assert!(all_over.get());
    }

    #[test]
    fn spread_work_does_not_use_the_time_around_it() {
        let files = numbers();
        at_some_pace(&Ok(false), |pace| {
            let slow = |_, _: &String| spend(Duration::from_millis(pace));
            within(Some(Duration::from_millis(400 * pace)), || {
                spend(Duration::from_millis(250 * pace));
                spread_over(3, &files, |path| path, slow);
                look()
            })
        });
        at_some_pace(&over::<bool>(""), |pace| {
            within(Some(Duration::from_millis(400 * pace)), || {
                spend(Duration::from_millis(250 * pace));
                spread_over(3, &files, |path| path, |_, _| ());
                spend(Duration::from_millis(250 * pace));
                look()
            })
        });
    }

    #[test]
    fn a_large_module_is_the_same_with_and_without_other_threads() {
        let fields = |at: usize| {
            let lines = (1..200).map(|number| format!("  string Field{at}X{number} = {number};"));
            lines.collect::<Vec<_>>().join("\n")
        };
        let mut files: crate::buf::Memory = (0..400_usize)
            .map(|at| {
                let import = at.checked_sub(1).unwrap_or(400);
                let text = format!(
                    "syntax = \"proto3\";\npackage p;\nimport \"{import}.proto\";\nmessage m{at} {{\n{}\n}}\n",
                    fields(at)
                );
                (format!("{at}.proto"), text)
            })
            .collect();
        files.add("400.proto", "syntax = \"proto3\";\npackage p;\n");
        files.add("buf.yaml", "version: v2\n");
        let all = Helpers::hire(usize::MAX);
        let alone = crate::buf::lint(&files, ".").map(|report| report.findings);
        drop(all);
        let shared = crate::buf::lint(&files, ".").map(|report| report.findings);
        assert!(alone.as_ref().is_ok_and(|findings| findings.len() > 80_000));
        assert_eq!(alone, shared);
    }

    #[test]
    fn a_small_module_needs_no_other_thread() {
        let here = std::thread::current().id();
        let id = |_, _: &String| std::thread::current().id();
        let threads = spread(BYTES_PER_HELPER - 1, &numbers(), |path| path, id);
        assert!(threads.iter().all(|id| *id == here));
    }

    #[test]
    fn spread_work_shares_the_time_of_a_file_with_the_work_around_it() {
        at_some_pace(&(over("3.proto"), true), |pace| {
            let slow = |index, _: &String| {
                if index == 3 {
                    spend(Duration::from_millis(300 * pace));
                }
            };
            let mut rounds = 0;
            let result = within(Some(Duration::from_millis(1000 * pace)), || {
                while rounds < 20 && !look() {
                    spread_over(3, &numbers(), |path| path, slow);
                    rounds += 1;
                }
            });
            (result, rounds < 20)
        });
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
