use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use super::directive::Disable;
use super::reader::{self, End, Reading, Wanted};
use super::shell::{Named, Program, Shell, program};
use super::{INLINE_NESTING, LintOptions, Room, read_file};
use crate::ast::File;
use crate::parser::{Lang, MAX_NESTING};

const MAX_BYTES: usize = 32 << 20;
const NOT_READ: u16 = 1091;
const BROKEN: u16 = 1094;

#[derive(Clone, Copy)]
enum Known {
    Read(usize),
    Broken,
    Foreign,
}

#[derive(Default)]
pub(super) struct Library {
    pub(super) main: Option<usize>,
    pub(super) text: String,
    pub(super) files: Vec<File>,
    pub(super) links: HashMap<usize, usize>,
    pub(super) annotated: Vec<usize>,
    pub(super) disabled: Vec<Disable>,
    spans: Vec<(usize, usize)>,
}

pub(super) struct Shelf<'o> {
    options: LintOptions<'o>,
    main: PathBuf,
    lang: Lang,
    ksh: bool,
    library: Library,
    room: Room,
    known: HashMap<PathBuf, Known>,
    max_nesting: u32,
    pub(super) too_deep: bool,
}

fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir
                if matches!(out.components().next_back(), Some(Component::Normal(_))) =>
            {
                _ = out.pop();
            }
            _ => out.push(part),
        }
    }
    out
}

impl<'o> Shelf<'o> {
    pub(super) fn new(
        path: &Path,
        text: &str,
        options: LintOptions<'o>,
        lang: Lang,
        ksh: bool,
        max_nesting: u32,
    ) -> Self {
        Self {
            options,
            main: normal(path),
            lang,
            ksh,
            library: Library {
                main: Some(text.len()),
                text: text.to_owned(),
                ..Library::default()
            },
            room: Room::default(),
            known: HashMap::new(),
            max_nesting,
            too_deep: false,
        }
    }

    pub(super) fn finish(self) -> Library {
        self.library
    }

    fn placed(&self, path: &str) -> PathBuf {
        let folder = self.main.parent().unwrap_or_else(|| Path::new(""));
        match path.strip_prefix("SCRIPTDIR") {
            Some("") => folder.to_owned(),
            Some(rest) if rest.starts_with('/') => folder.join(rest.trim_start_matches('/')),
            _ => PathBuf::from(path),
        }
    }

    fn candidates(&self, wanted: &Wanted) -> Vec<PathBuf> {
        let direct = self.placed(&wanted.path);
        let below = wanted.path.trim_start_matches('/');
        let mut found = vec![normal(&direct)];
        if below != wanted.path {
            found.push(normal(Path::new(below)));
        }
        let folders = wanted.folders.iter();
        found.extend(folders.map(|folder| normal(&self.placed(folder).join(below))));
        found
    }

    pub(super) fn link(&mut self, reading: &mut Reading, base: usize) {
        let mut notes = std::mem::take(&mut reading.notes);
        notes.retain_mut(|note| {
            let wanted = reading.wanted.get(&note.start);
            let Some(wanted) = wanted.filter(|_| note.code == NOT_READ) else {
                return true;
            };
            match self.find(wanted) {
                Some(Known::Read(file)) => {
                    _ = self.library.links.insert(base + note.start, file);
                    self.cover(&reading.directives.disabled, note.start, file);
                    reading.directives.resolved.push(note.start);
                    false
                }
                Some(Known::Broken) => {
                    note.code = BROKEN;
                    "This file has a syntax error, so what it sets is not known."
                        .clone_into(&mut note.message);
                    note.severity = super::Severity::Warning;
                    true
                }
                Some(Known::Foreign) => false,
                None => true,
            }
        });
        reading.notes = notes;
    }

    fn cover(&mut self, disabled: &[Disable], at: usize, file: usize) {
        let Some((start, stop)) = self.library.spans.get(file).copied() else {
            return;
        };
        let around = disabled
            .iter()
            .filter(|off| (off.start..off.stop).contains(&at))
            .map(|off| Disable {
                start,
                stop,
                ..*off
            });
        self.library.disabled.extend(around);
    }

    fn find(&mut self, wanted: &Wanted) -> Option<Known> {
        let load = self.options.source.filter(|_| !self.stopped())?;
        for path in self.candidates(wanted) {
            if let Some(known) = self.known.get(&path) {
                return Some(*known);
            }
            if self.library.text.len() > MAX_BYTES {
                return None;
            }
            if let Some(text) = load(&path) {
                if self.max_nesting == INLINE_NESTING {
                    self.too_deep = true;
                    return None;
                }
                return Some(self.add(path, &text, wanted));
            }
        }
        None
    }

    const fn stopped(&self) -> bool {
        self.too_deep && self.max_nesting < MAX_NESTING
    }

    fn add(&mut self, path: PathBuf, text: &str, wanted: &Wanted) -> Known {
        let source = self.options.config.and_then(|config| config.source.clone());
        let named = Named {
            by_path: self.ksh.then_some(Shell::Ksh),
            ..Named::default()
        };
        let mut reading = reader::read(
            text,
            source,
            wanted.folders.clone(),
            named,
            self.max_nesting,
        );
        self.too_deep |= reading.too_deep;
        let line = reading.shebang.as_ref().map(|shebang| &shebang.line);
        let foreign = reading.directives.shell.is_none()
            && line.is_some_and(|line| matches!(program(line), Program::Unsupported));
        if foreign || reading.end == End::Broken {
            let known = if foreign {
                Known::Foreign
            } else {
                Known::Broken
            };
            _ = self.known.insert(path, known);
            return known;
        }
        let file = self.library.files.len();
        self.library.files.push(File::default());
        _ = self.known.insert(path, Known::Read(file));
        self.library.text.push('\n');
        let base = self.library.text.len();
        self.library.text.push_str(text);
        let annotated = reading.directives.annotated.iter().map(|at| base + at);
        self.library.annotated.extend(annotated);
        let end = self.library.text.len();
        self.library.spans.push((base, end));
        let disabled = reading.directives.disabled.iter().map(|off| Disable {
            start: base + off.start,
            stop: end.min(base.saturating_add(off.stop)),
            ..*off
        });
        self.library.disabled.extend(disabled);
        self.link(&mut reading, base);
        match read_file(
            text,
            &reading,
            (&mut self.room, base),
            (self.lang, self.ksh),
            self.max_nesting,
        ) {
            Ok(read) => {
                if let Some(slot) = self.library.files.get_mut(file) {
                    *slot = read;
                }
            }
            Err(error) => self.too_deep |= error.is_too_deep(),
        }
        Known::Read(file)
    }
}
