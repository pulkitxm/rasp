#![forbid(unsafe_code)]

use std::ffi::CString;
use std::fs::File;
use std::io::{self, PipeReader, PipeWriter, Read as _};
use std::os::fd::{AsRawFd as _, OwnedFd};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::process::CommandExt as _;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};

use nix::spawn::{PosixSpawnAttr, PosixSpawnFileActions, PosixSpawnFlags, posix_spawnp};
use nix::sys::signal::{SigSet, Signal};
use nix::sys::wait::waitpid;
use nix::unistd::Pid;

const NAMES: [&str; 8] = [
    "as std does",
    "as std does, again",
    "one lock around all starts",
    "posix_spawn that closes all by default",
    "pool of 8 pipes",
    "pool of 16 pipes",
    "pool of 32 pipes",
    "pool of 128 pipes",
];
const CLOSE_BY_DEFAULT: i32 = 0x4000;

static ALL: Mutex<()> = Mutex::new(());

struct Pool {
    most: usize,
    starts: RwLock<()>,
    made: Mutex<Vec<(PipeReader, PipeWriter)>>,
}

static POOLS: [Pool; 4] = [Pool::of(8), Pool::of(16), Pool::of(32), Pool::of(128)];
static STEPS: AtomicUsize = AtomicUsize::new(0);
static NOW: AtomicUsize = AtomicUsize::new(0);

impl Pool {
    const fn of(most: usize) -> Self {
        Self {
            most,
            starts: RwLock::new(()),
            made: Mutex::new(Vec::new()),
        }
    }

    fn fill(&self, made: &mut Vec<(PipeReader, PipeWriter)>) {
        let missing = self.most.saturating_sub(made.len());
        if missing > 0
            && let Ok(_alone) = self.starts.try_write()
        {
            made.extend((0..missing).map_while(|_| io::pipe().ok()));
        }
    }

    fn pipe(&self) -> (PipeReader, PipeWriter) {
        let mut made = self.made.lock().unwrap();
        self.fill(&mut made);
        made.pop().unwrap_or_else(|| {
            let _alone = self.starts.write().unwrap();
            let first = io::pipe().unwrap();
            made.extend((0..self.most).map_while(|_| io::pipe().ok()));
            first
        })
    }

    fn start(&self, command: &mut Command) -> Child {
        let (stdout, for_stdout) = self.pipe();
        let (stderr, for_stderr) = self.pipe();
        command.stdout(for_stdout).stderr(for_stderr);
        let beside_others = self.starts.read().unwrap();
        let child = command.spawn();
        drop(beside_others);
        if let Ok(mut made) = self.made.try_lock() {
            self.fill(&mut made);
        }
        command.stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = child.unwrap();
        child.stdout = Some(OwnedFd::from(stdout).into());
        child.stderr = Some(OwnedFd::from(stderr).into());
        child
    }
}

enum Started {
    Child(Child),
    Bare(Pid, File, File),
}

fn close_by_default(words: &[&str]) -> Started {
    let (stdout, for_stdout) = io::pipe().unwrap();
    let (stderr, for_stderr) = io::pipe().unwrap();
    let mut files = PosixSpawnFileActions::init().unwrap();
    let nothing = File::open("/dev/null").unwrap();
    files.add_dup2(nothing.as_raw_fd(), 0).unwrap();
    files.add_dup2(for_stdout.as_raw_fd(), 1).unwrap();
    files.add_dup2(for_stderr.as_raw_fd(), 2).unwrap();
    let mut how = PosixSpawnAttr::init().unwrap();
    let mut flags = PosixSpawnFlags::POSIX_SPAWN_SETPGROUP
        | PosixSpawnFlags::POSIX_SPAWN_SETSIGDEF
        | PosixSpawnFlags::POSIX_SPAWN_SETSIGMASK;
    if cfg!(target_vendor = "apple") {
        flags |= PosixSpawnFlags::from_bits_retain(CLOSE_BY_DEFAULT.try_into().unwrap());
    }
    how.set_flags(flags).unwrap();
    how.set_pgroup(Pid::from_raw(0)).unwrap();
    how.set_sigmask(&SigSet::empty()).unwrap();
    let mut pipe = SigSet::empty();
    pipe.add(Signal::SIGPIPE);
    how.set_sigdefault(&pipe).unwrap();
    let words: Vec<CString> = words.iter().map(|word| CString::new(*word).unwrap()).collect();
    let environment: Vec<CString> = std::env::vars_os()
        .map(|(name, value)| {
            CString::new([name.as_bytes(), b"=", value.as_bytes()].concat()).unwrap()
        })
        .collect();
    let pid = posix_spawnp(&words[0], &files, &how, &words, &environment).unwrap();
    drop((for_stdout, for_stderr));
    Started::Bare(pid, OwnedFd::from(stdout).into(), OwnedFd::from(stderr).into())
}

fn start(words: &[&str], kind: usize) -> Started {
    NOW.store(kind, Ordering::Relaxed);
    STEPS.fetch_add(1, Ordering::Relaxed);
    let mut command = Command::new(words[0]);
    command.args(&words[1..]).stdin(Stdio::null()).process_group(0);
    Started::Child(match kind {
        0 | 1 => command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap(),
        2 => {
            let _one = ALL.lock().unwrap();
            command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
        }
        3 => return close_by_default(words),
        pool => POOLS[pool - 4].start(&mut command),
    })
}

fn finish(started: Started) -> usize {
    match started {
        Started::Child(child) => child.wait_with_output().unwrap().stdout.len(),
        Started::Bare(pid, mut stdout, mut stderr) => {
            let mut text = Vec::new();
            stdout.read_to_end(&mut text).unwrap();
            let count = text.len();
            stderr.read_to_end(&mut text).unwrap();
            waitpid(pid, None).unwrap();
            count
        }
    }
}

fn all(threads: usize, starts: usize, kind: usize) -> f64 {
    let started = Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                for _ in 0..starts / threads {
                    assert_eq!(finish(start(&["/usr/bin/true"], kind)), 0);
                }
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

fn speed(threads: usize, time: Duration) -> [f64; NAMES.len()] {
    let starts = 384;
    let began = Instant::now();
    let mut took: [Vec<f64>; NAMES.len()] = std::array::from_fn(|_| Vec::new());
    let mut rounds = 0;
    while began.elapsed() < time {
        for step in 0..NAMES.len() {
            let step = if rounds % 2 == 0 { step } else { NAMES.len() - 1 - step };
            let kind = (rounds / 2 + step) % NAMES.len();
            took[kind].push(all(threads, starts, kind));
        }
        rounds += 1;
    }
    let plain: Vec<f64> = took[0].iter().zip(&took[1]).map(|(a, b)| f64::midpoint(*a, *b)).collect();
    std::array::from_fn(|kind| {
        let apart = took[kind].iter().zip(&plain).map(|(own, plain)| (own / plain - 1.0) * 100.0);
        let (half, low, high) = middle(apart.collect());
        let (time, ..) = middle(took[kind].clone());
        println!("RESULT {threads} at once, {starts} starts, {rounds} rounds, {}: {time:.0} ms, {half:+.1} percent ({low:+.1} to {high:+.1})", NAMES[kind]);
        high
    })
}

fn guard() {
    std::thread::spawn(|| {
        let mut before = usize::MAX;
        loop {
            std::thread::sleep(Duration::from_secs(90));
            let steps = STEPS.load(Ordering::Relaxed);
            if steps == before {
                println!("RESULT nothing ends any more: {}", NAMES[NOW.load(Ordering::Relaxed)]);
                std::process::exit(1);
            }
            before = steps;
        }
    });
}

fn late(kind: usize, rounds: usize) {
    const LONG: Duration = Duration::from_millis(1500);
    let late = AtomicUsize::new(0);
    let asked = AtomicUsize::new(0);
    for _ in 0..rounds {
        std::thread::scope(|scope| {
            for thread in 0..32 {
                let (late, asked) = (&late, &asked);
                scope.spawn(move || {
                    if thread % 4 == 0 {
                        finish(start(&["/bin/sleep", "2"], kind));
                        return;
                    }
                    for _ in 0..8 {
                        let began = Instant::now();
                        finish(start(&["/usr/bin/true"], kind));
                        asked.fetch_add(1, Ordering::Relaxed);
                        late.fetch_add(usize::from(began.elapsed() > LONG), Ordering::Relaxed);
                    }
                });
            }
        });
    }
    println!("RESULT {}: {} of {} answers came late, as another program held the pipe", NAMES[kind], late.into_inner(), asked.into_inner());
}

fn much_text(kind: usize) {
    let bytes = 64 << 20;
    let took = (0..9).map(|_| {
        let began = Instant::now();
        assert_eq!(finish(start(&["/usr/bin/head", "-c", &bytes.to_string(), "/dev/zero"], kind)), bytes);
        began.elapsed().as_secs_f64() * 1000.0
    });
    println!("RESULT {}: {:.0} ms for 64 MiB of output", NAMES[kind], middle(took.collect()).0);
}

fn main() {
    let seconds: u64 = std::env::args().nth(1).map_or(600, |text| text.parse().unwrap());
    println!("RESULT {} processors", std::thread::available_parallelism().unwrap());
    guard();
    let mut slowest = [0.0_f64; NAMES.len()];
    for threads in [32, 64, 12, 6, 3, 1] {
        let high = speed(threads, Duration::from_secs(seconds));
        for (slowest, high) in slowest.iter_mut().zip(high) {
            *slowest = slowest.max(high);
        }
    }
    for (name, slowest) in NAMES.iter().zip(slowest) {
        println!("RESULT at worst {slowest:+.1} percent: {name}");
    }
    let passes = POOLS.iter().zip(&slowest[4..]).take(3).find(|(_, high)| **high <= 3.0);
    println!("RESULT the smallest pool that passes: {:?}", passes.map(|(pool, _)| pool.most));
    std::fs::create_dir_all("target").unwrap();
    std::fs::write("target/steadier-pool", passes.map_or(16, |(pool, _)| pool.most).to_string()).unwrap();
    for kind in [0, 3] {
        much_text(kind);
    }
    for kind in [0, 2, 3, 4, 5, 6, 7] {
        late(kind, 20);
    }
}
