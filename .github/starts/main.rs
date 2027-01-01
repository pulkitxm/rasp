use std::io::{PipeReader, PipeWriter};
use std::os::fd::OwnedFd;
use std::process::{Command, Stdio};
use std::sync::{Mutex, RwLock};
use std::time::Instant;

static STARTS: RwLock<()> = RwLock::new(());
static MADE: Mutex<Vec<(PipeReader, PipeWriter)>> = Mutex::new(Vec::new());

#[derive(Clone, Copy)]
struct Way {
    name: &'static str,
    at_once: usize,
    when_free: bool,
    both_by_one_look: bool,
}

fn two(way: Way) -> [(PipeReader, PipeWriter); 2] {
    if way.at_once == 0 {
        return [std::io::pipe().unwrap(), std::io::pipe().unwrap()];
    }
    let mut made = MADE.lock().unwrap();
    if way.when_free && made.len() < way.at_once {
        if let Ok(_alone) = STARTS.try_write() {
            while made.len() < way.at_once {
                made.push(std::io::pipe().unwrap());
            }
        }
    }
    if made.len() < 2 {
        let _alone = STARTS.write().unwrap();
        for _ in 0..way.at_once.max(2) {
            made.push(std::io::pipe().unwrap());
        }
    }
    [made.pop().unwrap(), made.pop().unwrap()]
}

fn one(way: Option<Way>) {
    let mut command = Command::new("/usr/bin/true");
    command.stdin(Stdio::null());
    let child = if let Some(way) = way {
        let [(out, to_out), (err, to_err)] = two(way);
        command.stdout(to_out).stderr(to_err);
        let beside = STARTS.read().unwrap();
        let child = command.spawn();
        drop(beside);
        drop(command);
        let mut child = child.unwrap();
        child.stdout = Some(OwnedFd::from(out).into());
        child.stderr = Some(OwnedFd::from(err).into());
        child
    } else {
        command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
    };
    child.wait_with_output().unwrap();
}

fn all(threads: usize, way: Option<Way>) -> f64 {
    let started = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| (0..240 / threads).for_each(|_| one(way)));
        }
    });
    MADE.lock().unwrap().clear();
    started.elapsed().as_secs_f64() * 1000.0
}

fn main() {
    let way = |name, at_once, when_free| Some(Way { name, at_once, when_free, both_by_one_look: true });
    let ways = [
        None,
        None,
        way("own pipes, no lock around them", 0, false),
        way("2 at once", 2, false),
        way("4 at once", 4, false),
        way("8 at once", 8, false),
        way("16 at once", 16, false),
        way("48 at once", 48, false),
        way("up to 4 when free", 4, true),
        way("up to 8 when free", 8, true),
        way("up to 16 when free", 16, true),
    ];
    for threads in [1, 3, 6, 12] {
        let mut times = ways.map(|_| Vec::new());
        for round in 0..44 {
            for step in 0..ways.len() {
                let at = (round + step) % ways.len();
                times[at].push(all(threads, ways[at]));
            }
        }
        let medians = times.map(|mut times| {
            times.sort_by(f64::total_cmp);
            times[22]
        });
        for (way, median) in ways.iter().zip(medians) {
            let name = way.map_or("as std does", |way| if way.both_by_one_look { way.name } else { "" });
            println!("RESULT {threads} threads, {name}: {median:.0} ms, {:+.1} percent", (median / medians[0] - 1.0) * 100.0);
        }
    }
}
