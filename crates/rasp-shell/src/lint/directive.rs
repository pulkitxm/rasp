use std::collections::BTreeMap;

use super::shell::Shell;

#[derive(Debug, Clone, Copy)]
pub(super) struct Disable {
    pub(super) start: usize,
    pub(super) stop: usize,
    pub(super) from: u16,
    pub(super) to: u16,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Analysis {
    #[default]
    Full,
    Local,
    Off,
}

impl Analysis {
    pub(super) fn from_name(name: &str) -> Option<Self> {
        match name {
            "true" | "full" => Some(Self::Full),
            "local" => Some(Self::Local),
            "false" | "none" => Some(Self::Off),
            _ => None,
        }
    }
}

#[derive(Debug, Default, Clone)]
pub(super) struct Directives {
    pub(super) shell: Option<Shell>,
    pub(super) disabled: Vec<Disable>,
    pub(super) enabled: Vec<String>,
    pub(super) annotated: Vec<usize>,
    pub(super) resolved: Vec<usize>,
    pub(super) analysis: Option<Analysis>,
    pub(super) external: Option<bool>,
}

impl Directives {
    pub(super) fn add(&mut self, outer: &Self) {
        self.shell = self.shell.or(outer.shell);
        self.analysis = self.analysis.or(outer.analysis);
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

#[derive(Debug)]
pub(super) struct Silenced(BTreeMap<(u16, u16), Vec<(usize, usize)>>);

impl Silenced {
    pub(super) fn new(directives: &Directives) -> Self {
        let mut places: BTreeMap<_, Vec<(usize, usize)>> = BTreeMap::new();
        for off in &directives.disabled {
            places
                .entry((off.from, off.to))
                .or_default()
                .push((off.start, off.stop));
        }
        for spans in places.values_mut() {
            spans.sort_unstable();
            spans.dedup_by(|next, last| {
                let joined = next.0 <= last.1;
                if joined {
                    last.1 = last.1.max(next.1);
                }
                joined
            });
        }
        Self(places)
    }

    pub(super) fn covers(&self, code: u16, at: usize) -> bool {
        self.0.iter().any(|((from, to), spans)| {
            let before = spans.partition_point(|span| span.0 <= at);
            (*from..=*to).contains(&code)
                && spans
                    .get(..before)
                    .and_then(<[_]>::last)
                    .is_some_and(|span| at < span.1)
        })
    }
}
