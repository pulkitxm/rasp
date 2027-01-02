use std::cell::OnceCell;

use crate::directive;
use crate::script::Script;
use crate::settings::Settings;
use crate::sources::{self, Files, Loaded, Loader, Unread};
use crate::tree::Tree;
use crate::{Dialect, Finding, Lines, check};

pub(crate) struct Folder(pub(crate) &'static [(&'static str, &'static str)]);

impl Files for Folder {
    fn read(&self, path: &str, _external: bool) -> Result<String, Unread> {
        let path = path.trim_start_matches("./");
        self.0
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, text)| (*text).to_owned())
            .ok_or(Unread::NotGiven)
    }
}

pub(crate) fn with_script<T>(dialect: &str, text: &str, work: impl Fn(&Script<'_>) -> T) -> T {
    with_files(dialect, text, &Folder(&[]), work)
}

pub(crate) fn with_files<T>(
    dialect: &str,
    text: &str,
    files: &dyn Files,
    work: impl Fn(&Script<'_>) -> T,
) -> T {
    let settings = Settings::default();
    let file = sources::parse(text).unwrap();
    let mut directives = sources::comments(&file, text);
    directive::place(&mut directives, &Tree::new([&file]), text);
    let mut loader = Loader {
        files,
        settings: &settings,
        loaded: vec![Loaded {
            name: "main.sh".to_owned(),
            file,
        }],
        sourced: Vec::new(),
        open: Vec::new(),
        folders: Vec::new(),
    };
    loader.follow(0, &directives);
    let Loader {
        loaded, sourced, ..
    } = loader;
    let tree = Tree::new(loaded.iter().map(|loaded| &loaded.file));
    let calls = sources::calls(&tree);
    work(&Script {
        text,
        name: "main.sh",
        dialect: Dialect::from_name(dialect).unwrap(),
        settings: &settings,
        tree,
        calls,
        directives: &directives,
        sourced: &sourced,
        known_events: OnceCell::new(),
        known_flow: OnceCell::new(),
        known_outline: OnceCell::new(),
    })
}

pub(crate) fn findings(code: u16, dialect: &str, text: &str, files: &Folder) -> Vec<Finding> {
    let settings = Settings {
        dialect: Dialect::from_name(dialect),
        included: vec![(code, code)],
        enabled: vec!["all".to_owned()],
        ..Settings::default()
    };
    check("main.sh", text, &settings, files).unwrap().findings
}

pub(crate) fn places(code: u16, dialect: &str, text: &str) -> Vec<String> {
    places_with(code, dialect, text, &Folder(&[]))
}

pub(crate) fn places_with(code: u16, dialect: &str, text: &str, files: &Folder) -> Vec<String> {
    let lines = Lines::new(text);
    findings(code, dialect, text, files)
        .iter()
        .map(|finding| {
            let (line, column) = lines.place(finding.start);
            let (end_line, end_column) = lines.place(finding.end);
            format!("{line}:{column}-{end_line}:{end_column}")
        })
        .collect()
}

pub(crate) fn fixed(code: u16, dialect: &str, text: &str) -> String {
    let mut edits: Vec<_> = findings(code, dialect, text, &Folder(&[]))
        .into_iter()
        .flat_map(|finding| finding.fix)
        .collect();
    edits.sort_by_key(|edit| (edit.start, edit.end));
    let mut fixed = text.to_owned();
    for edit in edits.into_iter().rev() {
        fixed.replace_range(edit.start..edit.end, &edit.text);
    }
    fixed
}
