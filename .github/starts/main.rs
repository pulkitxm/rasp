use std::process::{Command, Stdio};
use std::time::Instant;
use rasp_write::{Pipes, Start as _};

fn all(threads: usize, count: usize, locked: bool) -> f64 {
    let started = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| for _ in 0..count / threads {
                let mut command = Command::new("/usr/bin/true");
                command.stdin(Stdio::null());
                let child = if locked { command.start_with(Pipes::OUT) } else { command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() };
                child.unwrap().wait_with_output().unwrap();
            });
        }
    });
    started.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    for threads in [1, 3, 6, 12] {
        let mut times = [Vec::new(), Vec::new()];
        for round in 0..30 {
            for at in [round % 2, 1 - round % 2] {
                times[at].push(all(threads, 240, at == 1));
            }
        }
        let [free, locked] = times.map(|mut times| { times.sort_by(f64::total_cmp); (times[15], times[0]) });
        println!("RESULT 240 starts, {threads} threads: without the lock median {:.0} ms, best {:.0}; with the lock median {:.0} ms, best {:.0}; {:+.1} percent", free.0, free.1, locked.0, locked.1, (locked.0 / free.0 - 1.0) * 100.0);
    }
}
