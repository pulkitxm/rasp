use std::cell::OnceCell;

use rasp_shell::ast::{File, WordPart};
use rasp_shell::{Lang, ParseError};

use crate::commands::{Arg, Call};
use crate::dialect::Dialect;
use crate::directive::{self, Directive, Setting};
use crate::rules;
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
    pub(crate) folders: Vec<String>,
}

const MOST_FILES: usize = 200;
const SCRIPT_FOLDER: &str = "SCRIPTDIR";

fn search_folders(start: usize, directives: &[Directive]) -> Vec<String> {
    directives
        .iter()
        .filter(|directive| directive.covers(start))
        .flat_map(|directive| &directive.settings)
        .filter_map(|(_, setting)| match setting {
            Setting::SourcePath(path) => Some(path.clone()),
            _ => None,
        })
        .rev()
        .collect()
}

impl Loader<'_> {
    pub(crate) fn follow(&mut self, at: usize, directives: &[Directive]) {
        let (Some(first), Some(loaded)) = (self.loaded.first(), self.loaded.get(at)) else {
            return;
        };
        let folder = match first.name.rsplit_once('/') {
            Some((folder, _)) => folder.to_owned(),
            None => ".".to_owned(),
        };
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
                Ok(path) => {
                    let known = self.folders.len();
                    self.folders.extend(search_folders(start, directives));
                    let path = path.replacen(SCRIPT_FOLDER, &folder, 1);
                    let target = self.open(&path, &folder);
                    self.folders.truncate(known);
                    target
                }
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

    fn open(&mut self, path: &str, folder: &str) -> Target {
        if path == "/dev/null" {
            return Target::Empty;
        }
        let (found, text) = match self.read(path, folder) {
            Ok(found) => found,
            Err(reason) => {
                return Target::Unread {
                    path: path.to_owned(),
                    reason,
                };
            }
        };
        let mut known = self.loaded.iter().skip(1);
        if let Some(at) = known.position(|loaded| loaded.name == found) {
            let at = at + 1;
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
        match self.parsed(&found, &text) {
            Ok((file, directives)) => {
                let at = self.loaded.len();
                self.loaded.push(Loaded { name: found, file });
                self.follow(at, &directives);
                Target::Followed(at)
            }
            Err(reason) => Target::Broken {
                path: found,
                reason,
            },
        }
    }

    fn parsed(&self, name: &str, text: &str) -> Result<(File, Vec<Directive>), String> {
        let whole = parse(text)
            .ok()
            .filter(|file| !rules::reads_differently(&Tree::new([file]), text));
        let file = if let Some(file) = whole {
            file
        } else {
            let reading = rasp_shell::read_loosely(text, Lang::Bats);
            if let Some(stop) = reading.stop {
                return Err(stop.text);
            }
            reading.file
        };
        let mut directives = comments(&file, text);
        let tree = Tree::new([&file]);
        directive::place(&mut directives, &tree, text);
        let calls = calls(&tree);
        let stop = rules::unreadable(&Script {
            text,
            name,
            dialect: Dialect::Bash,
            settings: self.settings,
            tree,
            calls,
            directives: &directives,
            sourced: &[],
            known_events: OnceCell::new(),
            known_flow: OnceCell::new(),
            known_outline: OnceCell::new(),
        })
        .and_then(|unreadable| unreadable.stop);
        stop.map_or(Ok((file, directives)), |stop| Err(stop.text))
    }

    fn read(&self, path: &str, folder: &str) -> Result<(String, String), Unread> {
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
        self.folders
            .iter()
            .rev()
            .chain(&self.settings.source_paths)
            .find_map(|base| read(format!("{}/{path}", base.replace(SCRIPT_FOLDER, folder))).ok())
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

#[cfg(test)]
mod tests {
    use super::Target;
    use crate::testing::{Folder, places_with, with_files};

    fn is_followed(text: &'static str) -> bool {
        let files = Folder(Box::leak(Box::new([("a", text)])));
        with_files("bash", ". ./a", &files, |script| {
            matches!(script.sourced[0].target, Target::Followed(_))
        })
    }

    #[test]
    fn folders_are_handed_down_and_belong_to_the_checked_script() {
        let files = Folder(&[
            ("one/two.sh", ". lib.sh"),
            ("one/own.sh", ". SCRIPTDIR/lib.sh"),
            ("z/lib.sh", "a=1"),
            ("lib.sh", "a=1"),
        ]);
        for (text, followed) in [
            ("# shellcheck source-path=z\n. one/two.sh", "z/lib.sh"),
            (". one/own.sh", "lib.sh"),
            (
                "# shellcheck source=SCRIPTDIR/z/lib.sh\n. \"$1\"",
                "z/lib.sh",
            ),
        ] {
            with_files("bash", text, &files, |script| {
                let targets = script.sourced.iter().map(|sourced| &sourced.target);
                assert!(
                    targets
                        .clone()
                        .all(|target| matches!(target, Target::Followed(_))),
                    "{followed}: {targets:?}"
                );
            });
        }
    }

    #[test]
    fn a_sourced_script_is_read_like_the_script_itself() {
        for text in [
            "a=1",
            "if !a; then b; fi",
            "{a; }",
            "[ $a =b ]",
            "[ $a = b && $c = d ]",
        ] {
            assert!(is_followed(text), "{text}");
        }
        for text in [
            "if a; then",
            "[ $a = b && $c = d]",
            "[ a b ]",
            "if a; then fi",
        ] {
            assert!(!is_followed(text), "{text}");
        }
    }

    #[test]
    fn a_script_that_is_read_by_what_it_reads_is_followed_once() {
        let files = Folder(&[
            ("main.sh", "x=1\n. b.sh"),
            ("b.sh", "y=2\n. main.sh"),
            ("c.sh", ". c.sh"),
        ]);
        let text = "x=1\n. b.sh";
        assert_eq!(places_with(2034, "bash", text, &files), [""; 0]);
        let text = "x=1\n. c.sh";
        assert_eq!(places_with(2034, "bash", text, &files), ["1:1-1:2"]);
    }
}
