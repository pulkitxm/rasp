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

fn middle(mut values: Vec<f64>) -> (f64, f64, f64) {
    values.sort_by(f64::total_cmp);
    let count = values.len() as f64;
    let half = 0.98 * count.sqrt();
    let at = |place: f64| values[place.clamp(0.0, count - 1.0) as usize];
    (at(count / 2.0), at(count / 2.0 - half), at(count / 2.0 + half))
}

fn main() {
    for threads in [3, 6, 12] {
        let mut ratios = [Vec::new(), Vec::new()];
        let mut plain = Vec::new();
        for round in 0..1000 {
            let mut took = [0.0; 3];
            for step in 0..3 {
                let kind = if round % 2 == 0 { (round / 2 + step) % 3 } else { (round / 2 + 3 - step) % 3 };
                took[kind] = all(threads, kind);
            }
            plain.push(took[0]);
            ratios[0].push((took[1] / took[0] - 1.0) * 100.0);
            ratios[1].push((took[2] / took[0] - 1.0) * 100.0);
        }
        let [locked, again] = ratios.map(middle);
        println!("RESULT median and its 95 percent limits, 240 starts, {threads} threads, {:.0} ms: rasp {:+.1} percent ({:+.1} to {:+.1}); the same as std again {:+.1} percent ({:+.1} to {:+.1})", middle(plain).0, locked.0, locked.1, locked.2, again.0, again.1, again.2);
    }
}
