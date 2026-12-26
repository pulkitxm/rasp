#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Point {
    Checked,
    Swapped,
    Returned,
}

pub(crate) fn at(point: Point) {
    pause_at(match point {
        Point::Checked => "checked",
        Point::Swapped => "swapped",
        Point::Returned => "returned",
    });
}

#[cfg(debug_assertions)]
pub fn pause_at(name: &str) {
    use std::path::PathBuf;
    use std::sync::LazyLock;
    use std::time::{Duration, Instant};

    static FOLDER: LazyLock<Option<PathBuf>> =
        LazyLock::new(|| std::env::var_os("RASP_PAUSE_SAVES").map(PathBuf::from));
    let Some(folder) = &*FOLDER else {
        return;
    };
    let asked = folder.join(name);
    if std::fs::rename(&asked, asked.with_extension("reached")).is_err() {
        return;
    }
    let started = Instant::now();
    while asked.with_extension("reached").exists() && started.elapsed() < Duration::from_mins(1) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(not(debug_assertions))]
pub const fn pause_at(_: &str) {}
