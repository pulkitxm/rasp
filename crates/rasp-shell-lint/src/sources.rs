use rasp_shell::ast::{File, WordPart};
use rasp_shell::{Lang, ParseError};

use crate::commands::{Arg, Call};
use crate::directive::{self, Directive, Setting};
use crate::script::Script;
use crate::settings::Settings;
use crate::tree::{Id, Tree};
use crate::words;

pub trait Files: Sync {
    fn read(&self, path: &str, external: bool) -> Result<String, Unread>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unread {
    NotGiven,
    Missing(String),
}

#[derive(Debug, Clone, Copy)]
pub struct NoFiles;

impl Files for NoFiles {
    fn read(&self, _path: &str, _external: bool) -> Result<String, Unread> {
        Err(Unread::NotGiven)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Followed(usize),
    Empty,
    NotConstant,
    Unread { path: String, reason: Unread },
    Broken { path: String, reason: String },
    Loops(String),
}

#[derive(Debug, Clone)]
pub struct Sourced {
    pub file: usize,
    pub start: usize,
    pub target: Target,
}

#[derive(Debug)]
pub(crate) struct Loaded {
    pub(crate) name: String,
    pub(crate) file: File,
}

pub(crate) struct Loader<'s> {
    pub(crate) files: &'s dyn Files,
    pub(crate) settings: &'s Settings,
    pub(crate) loaded: Vec<Loaded>,
    pub(crate) sourced: Vec<Sourced>,
    pub(crate) open: Vec<usize>,
}

const MOST_FILES: usize = 200;

impl Loader<'_> {
    pub(crate) fn follow(&mut self, at: usize, directives: &[Directive]) {
        let Some(loaded) = self.loaded.get(at) else {
            return;
        };
        let name = loaded.name.clone();
        let wanted: Vec<(usize, Result<String, Target>)> = {
            let tree = Tree::new([&loaded.file]);
            calls(&tree)
                .iter()
                .filter(|call| is_source(call))
                .map(|call| (tree.span(call.id).0, named(call, directives, &tree)))
                .collect()
        };
        self.open.push(at);
        for (start, wanted) in wanted {
            let target = match wanted {
                Ok(path) => self.open(&path, start, &name, directives),
                Err(target) => target,
            };
            self.sourced.push(Sourced {
                file: at,
                start,
                target,
            });
        }
        _ = self.open.pop();
    }

    fn open(&mut self, path: &str, start: usize, from: &str, directives: &[Directive]) -> Target {
        if path == "/dev/null" {
            return Target::Empty;
        }
        let (found, text) = match self.read(path, start, from, directives) {
            Ok(found) => found,
            Err(reason) => {
                return Target::Unread {
                    path: path.to_owned(),
                    reason,
                };
            }
        };
        if let Some(at) = self.loaded.iter().position(|loaded| loaded.name == found) {
            return if self.open.contains(&at) {
                Target::Loops(found)
            } else {
                Target::Followed(at)
            };
        }
        if self.loaded.len() >= MOST_FILES {
            return Target::Unread {
                path: found,
                reason: Unread::NotGiven,
            };
        }
        match parse(&text) {
            Ok(file) => {
                let at = self.loaded.len();
                let tree = Tree::new([&file]);
                let mut directives = comments(&file, &text);
                directive::place(&mut directives, &tree, &text);
                drop(tree);
                self.loaded.push(Loaded { name: found, file });
                self.follow(at, &directives);
                Target::Followed(at)
            }
            Err(error) => Target::Broken {
                path: found,
                reason: error.to_string(),
            },
        }
    }

    fn read(
        &self,
        path: &str,
        start: usize,
        from: &str,
        directives: &[Directive],
    ) -> Result<(String, String), Unread> {
        let read = |path: String| {
            self.files
                .read(&path, self.settings.external_sources)
                .map(|text| (path, text))
        };
        let first = match read(path.to_owned()) {
            Ok(found) => return Ok(found),
            Err(reason) => reason,
        };
        if path.starts_with('/') {
            return Err(first);
        }
        let folder = from.rsplit_once('/').map_or(".", |(folder, _)| folder);
        directives
            .iter()
            .filter(|directive| directive.covers(start))
            .flat_map(|directive| &directive.settings)
            .filter_map(|(_, setting)| match setting {
                Setting::SourcePath(path) => Some(path),
                _ => None,
            })
            .chain(&self.settings.source_paths)
            .find_map(|base| read(format!("{}/{path}", base.replace("SCRIPTDIR", folder))).ok())
            .ok_or(first)
    }
}

pub(crate) fn parse(text: &str) -> Result<File, ParseError> {
    match rasp_shell::parse(text, Lang::Bats) {
        Err(error) if error.is_too_deep() => Err(error),
        Err(error) => rasp_shell::parse(text, Lang::Mksh).map_err(|_| error),
        Ok(file) => Ok(file),
    }
}

pub(crate) fn comments(file: &File, text: &str) -> Vec<Directive> {
    file.comments
        .iter()
        .filter_map(|(hash, end)| {
            let start = crate::tree::offset(*hash);
            directive::parse(text.get(start..crate::tree::offset(*end))?, start)
        })
        .collect()
}

pub(crate) fn calls<'a>(tree: &Tree<'a>) -> Vec<Call<'a>> {
    tree.all_ids().filter_map(|id| Call::of(tree, id)).collect()
}

#[must_use]
pub fn is_source(call: &Call<'_>) -> bool {
    call.at == 0 && call.is(&[".", "source"]) && !call.args().is_empty()
}

fn starts_at_home(arg: &Arg<'_>) -> bool {
    arg.word.is_some_and(|word| {
        matches!(word.parts.first(), Some(WordPart::Lit(lit)) if words::name(lit).starts_with('~'))
    })
}

fn named(call: &Call<'_>, directives: &[Directive], tree: &Tree<'_>) -> Result<String, Target> {
    let start = tree.span(call.id).0;
    let stated = directives
        .iter()
        .rev()
        .filter(|directive| directive.covers(start))
        .flat_map(|directive| &directive.settings)
        .find_map(|(_, setting)| match setting {
            Setting::Source(path) => Some(path.clone()),
            _ => None,
        });
    if let Some(path) = stated {
        return Ok(path);
    }
    let arg = match call.args() {
        [dashes, arg, ..] if dashes.is("--") => arg,
        [arg, ..] => arg,
        [] => return Err(Target::NotConstant),
    };
    if starts_at_home(arg) {
        return Err(Target::NotConstant);
    }
    if let Some(path) = &arg.literal {
        return Ok(path.clone().into_owned());
    }
    arg.word
        .map(|word| words::with_holes(word, '\0'))
        .and_then(|text| {
            text.strip_prefix('\0')
                .filter(|rest| rest.starts_with('/') && !rest.contains('\0'))
                .map(|rest| format!(".{rest}"))
        })
        .ok_or(Target::NotConstant)
}

impl<'a> Script<'a> {
    #[must_use]
    pub fn target(&self, call: &Call<'a>) -> Option<&Target> {
        let file = self.tree.file_of(call.id);
        let start = self.span(call.id).0;
        self.sourced
            .iter()
            .find(|sourced| sourced.file == file && sourced.start == start)
            .map(|sourced| &sourced.target)
    }

    #[must_use]
    pub fn sourced_by(&self, call: &Call<'a>) -> Option<Id> {
        if !is_source(call) {
            return None;
        }
        match self.target(call)? {
            Target::Followed(file) => self.tree.file(*file),
            _ => None,
        }
    }
}
