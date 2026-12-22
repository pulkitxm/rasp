use super::shell::Shell;

pub(super) struct Disable {
    pub(super) start: usize,
    pub(super) stop: usize,
    pub(super) from: u16,
    pub(super) to: u16,
}

#[derive(Default)]
pub(super) struct Directives {
    pub(super) shell: Option<Shell>,
    pub(super) disabled: Vec<Disable>,
    pub(super) enabled: Vec<String>,
    pub(super) annotated: Vec<usize>,
}

impl Directives {
    pub(super) fn annotates(&self, at: usize) -> bool {
        self.annotated.binary_search(&at).is_ok()
    }

    pub(super) fn disables(&self, code: u16, at: usize) -> bool {
        self.disabled
            .iter()
            .any(|off| (off.from..=off.to).contains(&code) && (off.start..off.stop).contains(&at))
    }
}
