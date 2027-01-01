use std::fs::File;
use std::os::fd::OwnedFd;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use nix::fcntl::{FcntlArg, OFlag, fcntl, open};
use nix::sys::stat::Mode;
use rasp_write::{Pipes, Start as _};

static NUMBER: AtomicUsize = AtomicUsize::new(0);

fn fifo(folder: &std::path::Path) -> (OwnedFd, OwnedFd) {
    let path = folder.join(NUMBER.fetch_add(1, Ordering::Relaxed).to_string());
    nix::unistd::mkfifo(&path, Mode::S_IRUSR | Mode::S_IWUSR).unwrap();
    let reader = open(&path, OFlag::O_RDONLY | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC, Mode::empty()).unwrap();
    let writer = open(&path, OFlag::O_WRONLY | OFlag::O_CLOEXEC, Mode::empty()).unwrap();
    fcntl(&reader, FcntlArg::F_SETFL(OFlag::empty())).unwrap();
    std::fs::remove_file(&path).unwrap();
    (reader, writer)
}

fn one(kind: usize, folder: &std::path::Path) {
    let mut command = Command::new("/usr/bin/true");
    command.stdin(Stdio::null());
    let child = match kind {
        0 => command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap(),
        1 => command.start_with(Pipes::OUT).unwrap(),
        _ => {
            let (out, to_out) = fifo(folder);
            let (err, to_err) = fifo(folder);
            let mut child = command.stdout(to_out).stderr(to_err).spawn().unwrap();
            drop(command);
            child.stdout = Some(out.into());
            child.stderr = Some(err.into());
            child
        }
    };
    child.wait_with_output().unwrap();
}

fn all(threads: usize, kind: usize, folder: &std::path::Path) -> f64 {
    let started = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| (0..240 / threads).for_each(|_| one(kind, folder)));
        }
    });
    started.elapsed().as_secs_f64() * 1000.0
}

fn copied(kind: usize, folder: &std::path::Path) -> f64 {
    let started = Instant::now();
    let mut command = Command::new("/bin/dd");
    command.args(["if=/dev/zero", "bs=65536", "count=2000"]).stderr(Stdio::null());
    let mut child = if kind == 0 {
        command.stdout(Stdio::piped()).spawn().unwrap()
    } else {
        let (out, to_out) = fifo(folder);
        let mut child = command.stdout(to_out).spawn().unwrap();
        child.stdout = Some(out.into());
        child
    };
    drop(command);
    let mut out = File::from(OwnedFd::from(child.stdout.take().unwrap()));
    let bytes = std::io::copy(&mut out, &mut std::io::sink()).unwrap();
    assert_eq!(bytes, 65536 * 2000);
    child.wait().unwrap();
    started.elapsed().as_secs_f64() * 1000.0
}

fn middle(times: &mut [f64]) -> String {
    times.sort_by(f64::total_cmp);
    format!("{:.1} (best {:.1})", times[times.len() / 2], times[0])
}

fn main() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    for threads in [1, 3, 6, 12] {
        let mut times = [Vec::new(), Vec::new(), Vec::new()];
        for round in 0..45 {
            for step in 0..3 {
                let kind = (round + step) % 3;
                times[kind].push(all(threads, kind, folder));
            }
        }
        let [free, locked, named] = times.each_mut().map(|times| middle(times));
        println!("RESULT 240 starts in ms, {threads} threads: as std does {free}; lock for the pipes {locked}; named pipes {named}");
    }
    let mut times = [Vec::new(), Vec::new()];
    for round in 0..40 {
        times[round % 2].push(copied(round % 2, folder));
    }
    let [free, named] = times.each_mut().map(|times| middle(times));
    println!("RESULT 125 MB through a pipe in ms: as std does {free}; named pipe {named}");
}
