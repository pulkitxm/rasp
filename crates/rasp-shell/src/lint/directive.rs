use super::shell::Shell;

#[derive(Debug, Clone, Copy)]
pub(super) struct Disable {
    pub(super) start: usize,
    pub(super) stop: usize,
    pub(super) from: u16,
    pub(super) to: u16,
}

#[derive(Debug, Default, Clone)]
pub(super) struct Directives {
    pub(super) shell: Option<Shell>,
    pub(super) disabled: Vec<Disable>,
    pub(super) enabled: Vec<String>,
    pub(super) annotated: Vec<usize>,
    pub(super) resolved: Vec<usize>,
    pub(super) extended: Option<bool>,
    pub(super) external: Option<bool>,
}

impl Directives {
    pub(super) fn add(&mut self, outer: &Self) {
        self.shell = self.shell.or(outer.shell);
        self.extended = self.extended.or(outer.extended);
        self.disabled.extend(outer.disabled.iter().copied());
        self.enabled.extend(outer.enabled.iter().cloned());
    }

    pub(super) fn annotates(&self, at: usize) -> bool {
        self.annotated.binary_search(&at).is_ok()
    }

    pub(super) fn resolves(&self, at: usize) -> bool {
        self.resolved.binary_search(&at).is_ok()
    }

    pub(super) fn disables_everywhere(&self, code: u16) -> bool {
        self.disables(code, usize::MAX - 1)
    }

    pub(super) fn disables(&self, code: u16, at: usize) -> bool {
        self.disabled
            .iter()
            .any(|off| (off.from..=off.to).contains(&code) && (off.start..off.stop).contains(&at))
    }
}
