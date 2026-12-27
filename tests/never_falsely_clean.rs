#![cfg(unix)]

#[path = "support/falsely_clean/areas.rs"]
mod areas;
#[path = "support/falsely_clean/configs.rs"]
mod configs;
#[path = "support/falsely_clean/faults.rs"]
mod faults;
#[path = "support/falsely_clean/run.rs"]
mod run;
#[path = "support/falsely_clean/samples.rs"]
mod samples;
#[path = "support/falsely_clean/table.rs"]
mod table;
#[path = "support/falsely_clean/tools.rs"]
mod tools;
#[path = "support/falsely_clean/trials.rs"]
mod trials;

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use areas::{Command, Format};
use table::Reason;
use trials::Trial;

const BUSY: usize = 8;
const WAITING: usize = 10;

fn share(trials: &[Trial], workers: usize) -> Vec<String> {
    let next = AtomicUsize::new(0);
    let wrong = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            drop(scope.spawn(|| {
                while let Some(trial) = trials.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let found = trial.run();
                    wrong.lock().unwrap().extend(found);
                }
            }));
        }
    });
    wrong.into_inner().unwrap()
}

#[test]
fn no_cell_of_the_table_is_falsely_clean() {
    println!("{}", table::shown());
    let trials = Command::ALL.into_iter().flat_map(|command| {
        Reason::ALL.into_iter().flat_map(move |reason| {
            Format::ALL
                .into_iter()
                .flat_map(move |format| Trial::all(command, reason, format))
        })
    });
    let (waiting, busy): (Vec<Trial>, Vec<Trial>) = trials.partition(Trial::waits);
    let wrong = std::thread::scope(|scope| {
        let waiting = scope.spawn(|| share(&waiting, WAITING));
        let mut wrong = share(&busy, BUSY);
        wrong.extend(waiting.join().unwrap());
        wrong.sort();
        wrong
    });
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
