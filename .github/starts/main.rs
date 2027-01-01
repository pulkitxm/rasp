use std::process::{Command, Stdio};
use std::time::Instant;

use rasp_write::{Pipes, Start as _};

fn all(threads: usize, kind: usize) -> f64 {
    let started = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| for _ in 0..240 / threads {
                let mut command = Command::new("/usr/bin/true");
                command.stdin(Stdio::null());
                let child = if kind == 1 { command.start_with(Pipes::OUT) } else { command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() };
                child.unwrap().wait_with_output().unwrap();
            });
        }
    });
    started.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    for threads in [1, 3, 6, 12] {
        let mut times = [Vec::new(), Vec::new(), Vec::new()];
        for round in 0..60 {
            for step in 0..3 {
                let kind = (round + step) % 3;
                times[kind].push(all(threads, kind));
            }
        }
        let [free, locked, again] = times.map(|mut times| {
            times.sort_by(f64::total_cmp);
            times[30]
        });
        let more = |time: f64| (time / free - 1.0) * 100.0;
        println!("RESULT 240 starts, {threads} threads: as std does {free:.0} ms; rasp {locked:.0} ms, {:+.1} percent; as std does, measured again {again:.0} ms, {:+.1} percent", more(locked), more(again));
    }
}
