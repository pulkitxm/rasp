use std::io::Write as _;
use std::sync::{Mutex, PoisonError};

static WORDS: Mutex<Option<String>> = Mutex::new(None);

pub(crate) struct LastWords(());

impl LastWords {
    pub(crate) fn new(text: String) -> Self {
        crate::child::watch_signals();
        #[cfg(windows)]
        crate::child::clean_up_after_ctrl_c();
        *WORDS.lock().unwrap_or_else(PoisonError::into_inner) = Some(text);
        Self(())
    }
}

impl Drop for LastWords {
    fn drop(&mut self) {
        *WORDS.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

pub(crate) fn say() {
    #[cfg(unix)]
    use std::os::fd::AsFd as _;
    #[cfg(windows)]
    use std::os::windows::io::AsHandle as _;

    let words = WORDS.try_lock().ok().and_then(|mut words| words.take());
    let Some(words) = words else {
        return;
    };
    #[cfg(unix)]
    let unlocked = std::io::stderr().as_fd().try_clone_to_owned();
    #[cfg(windows)]
    let unlocked = std::io::stderr().as_handle().try_clone_to_owned();
    if let Ok(unlocked) = unlocked {
        let text = format!("rasp: {}\n", crate::style::visible_lines(&words));
        drop(std::fs::File::from(unlocked).write_all(text.as_bytes()));
    }
}
