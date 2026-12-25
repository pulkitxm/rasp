use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context as _, Result};

pub(super) static STOPPED: AtomicBool = AtomicBool::new(false);

pub(super) fn requested() -> bool {
    STOPPED.load(Ordering::Acquire)
}

#[cfg(unix)]
pub(super) fn on_request(tell: impl Fn() + Send + 'static) -> Result<()> {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    let mut signals = signal_hook::iterator::Signals::new([SIGINT, SIGTERM, SIGHUP])
        .context("cannot listen for Ctrl-C")?;
    drop(
        std::thread::Builder::new()
            .name("rasp-watch-stop".to_owned())
            .spawn(move || {
                for _ in signals.forever() {
                    STOPPED.store(true, Ordering::Release);
                    tell();
                }
            })
            .context("cannot listen for Ctrl-C")?,
    );
    Ok(())
}

#[cfg(not(unix))]
pub(super) fn on_request(tell: impl Fn() + Send + 'static) -> Result<()> {
    ctrlc::set_handler(move || {
        STOPPED.store(true, Ordering::Release);
        tell();
    })
    .context("cannot listen for Ctrl-C")
}
