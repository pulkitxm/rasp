/*!
Decides what an import means when no buf.yaml says where the sources start.
*/

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::files::Files;
use super::lines::Range;
use super::load::{Slot, slots};
use super::workspace::Workspace;
use super::{Notice, Report, attempt};

const MAX_ROUNDS: usize = 3;

pub type EndingWith<'g> = dyn Fn(&str) -> Vec<String> + Sync + 'g;

pub struct Guess<'g> {
    pub build_adds_imports: bool,
    pub ending_with: &'g EndingWith<'g>,
}

impl fmt::Debug for Guess<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut output = formatter.debug_struct("Guess");
        output
            .field("build_adds_imports", &self.build_adds_imports)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    Absent,
    Several(Vec<String>),
    Misfit {
        candidate: String,
        path: String,
        line: usize,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Unresolved {
    pub path: String,
    pub line: usize,
    pub import: String,
    pub reason: Reason,
}

pub(super) enum Elsewhere {
    One(String),
    Several(Vec<String>),
    Nowhere,
}

impl Guess<'_> {
    pub(super) fn find(&self, files: &impl Files, path: &str) -> Elsewhere {
        let found = (self.ending_with)(path);
        let Some((first, others)) = found.split_first() else {
            return Elsewhere::Nowhere;
        };
        let text = |path: &String| files.read(path).ok().flatten();
        let same = others.is_empty() || {
            let wanted = text(first);
            wanted.is_some() && others.iter().all(|other| text(other) == wanted)
        };
        if same {
            Elsewhere::One(first.clone())
        } else {
            Elsewhere::Several(found)
        }
    }
}

pub(super) type Error = (String, Range, String);
pub(super) type Edge = (String, String);
pub(super) type Refused = BTreeMap<Edge, Reason>;

pub(super) struct Attempt {
    pub(super) report: Report,
    pub(super) errors: BTreeSet<Error>,
    pub(super) borrowed: BTreeMap<Edge, String>,
    pub(super) blamed: BTreeMap<Error, BTreeSet<Edge>>,
}

impl Attempt {
    fn refuse(&self, error: &Error, edges: &BTreeSet<Edge>, refused: &mut Refused) -> bool {
        let (path, range, message) = error;
        let before = refused.len();
        for edge in edges {
            let Some(candidate) = self.borrowed.get(edge) else {
                continue;
            };
            refused
                .entry(edge.clone())
                .or_insert_with(|| Reason::Misfit {
                    candidate: candidate.clone(),
                    path: path.clone(),
                    line: range.start_line,
                    message: message.clone(),
                });
        }
        refused.len() > before
    }

    fn refuse_blamed(&self, certain: &BTreeSet<Error>, refused: &mut Refused) -> bool {
        let mut is_new = false;
        for (error, edges) in &self.blamed {
            if !certain.contains(error) {
                is_new |= self.refuse(error, edges, refused);
            }
        }
        is_new
    }
}

pub(super) fn lint(
    files: &impl Files,
    workspace: &Workspace,
    notices: Vec<Notice>,
    guess: &Guess<'_>,
) -> Result<Report, String> {
    let slots: Vec<Slot> = slots(workspace);
    let run = |refused: &Refused| {
        attempt(
            files,
            workspace,
            &slots,
            notices.clone(),
            Some((guess, refused)),
        )
    };
    let mut refused = Refused::new();
    let mut tried = run(&refused)?;
    if tried.borrowed.is_empty() || tried.errors.is_empty() {
        return Ok(tried.report);
    }
    let every: BTreeSet<Edge> = tried.borrowed.keys().cloned().collect();
    let mut all = Refused::new();
    tried.refuse_blamed(&BTreeSet::new(), &mut all);
    if let Some(error) = tried.errors.first() {
        tried.refuse(error, &every, &mut all);
    }
    let certain = run(&all)?;
    for _ in 0..MAX_ROUNDS {
        if tried.errors.is_subset(&certain.errors) {
            return Ok(tried.report);
        }
        if !tried.refuse_blamed(&certain.errors, &mut refused) {
            break;
        }
        tried = run(&refused)?;
    }
    Ok(if tried.errors.is_subset(&certain.errors) {
        tried.report
    } else {
        certain.report
    })
}
