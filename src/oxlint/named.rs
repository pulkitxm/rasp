use std::ffi::{OsStr, OsString};
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

const WORTH_SHORTENING: usize = 8;

pub(super) struct Shortened<'a> {
    pub(super) args: Vec<OsString>,
    runs: Vec<&'a [OsString]>,
}

impl<'a> Shortened<'a> {
    pub(super) fn of(args: &'a [OsString]) -> Self {
        let mut shortened = Self {
            args: Vec::new(),
            runs: Vec::new(),
        };
        let mut next = 0;
        for run in runs(args) {
            shortened
                .args
                .extend_from_slice(args.get(next..run.start).unwrap_or_default());
            shortened.args.push(mark(shortened.runs.len()));
            next = run.end;
            shortened.runs.push(args.get(run).unwrap_or_default());
        }
        shortened
            .args
            .extend_from_slice(args.get(next..).unwrap_or_default());
        shortened
    }

    pub(super) const fn is_whole(&self) -> bool {
        self.runs.is_empty()
    }

    pub(super) fn restore(&self, paths: Vec<PathBuf>) -> Option<Vec<PathBuf>> {
        let mut restored = Vec::with_capacity(self.runs.iter().map(|run| run.len()).sum());
        let mut runs = self.runs.iter().enumerate().peekable();
        for path in paths {
            match runs.next_if(|(at, _)| path.as_os_str() == mark(*at)) {
                Some((_, run)) => restored.extend(run.iter().map(PathBuf::from)),
                None => restored.push(path),
            }
        }
        runs.next().is_none().then_some(restored)
    }
}

fn mark(at: usize) -> OsString {
    format!("\0{at}").into()
}

fn runs(args: &[OsString]) -> Vec<Range<usize>> {
    let ended = args.iter().position(|arg| arg == "--");
    let mut found = Vec::new();
    let mut start = 0;
    for at in 0..=args.len() {
        let is_path = args.get(at).is_some_and(|arg| {
            plain(arg)
                && match ended {
                    Some(ended) if at > ended => true,
                    _ => {
                        let before = at.checked_sub(1).and_then(|at| args.get(at));
                        !is_flag(arg) && before.is_some_and(|before| !is_flag(before))
                    }
                }
        });
        if !is_path {
            if at - start >= WORTH_SHORTENING {
                found.push(start..at);
            }
            start = at + 1;
        }
    }
    found
}

fn is_flag(arg: &OsStr) -> bool {
    arg.as_encoded_bytes().starts_with(b"-")
}

fn plain(arg: &OsStr) -> bool {
    !arg.is_empty()
        && !Path::new(arg)
            .components()
            .any(|part| part == Component::ParentDir)
}
