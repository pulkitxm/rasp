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

const MAX_ROUNDS: usize = 5;

pub type EndingWith<'g> = dyn Fn(&str) -> Vec<String> + Sync + 'g;
pub type BuildAddsImports<'g> = dyn Fn(&str) -> bool + Sync + 'g;

pub struct Guess<'g> {
    pub build_adds_imports: &'g BuildAddsImports<'g>,
    pub ending_with: &'g EndingWith<'g>,
}

impl fmt::Debug for Guess<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Guess").finish_non_exhaustive()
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
        others: usize,
    },
    Untaken(String),
    Behind(Box<Unresolved>),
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

#[derive(Clone)]
pub(super) struct Loan {
    pub(super) edge: Edge,
    pub(super) candidate: String,
    pub(super) target: usize,
    pub(super) is_public: bool,
}

impl Loan {
    pub(super) fn is_in_one_root(&self) -> bool {
        let (importer, import) = &self.edge;
        let root = self.candidate.strip_suffix(import.as_str());
        root.is_some_and(|root| importer.starts_with(root))
    }
}

pub(super) struct Attempt {
    pub(super) report: Report,
    pub(super) loans: Vec<Loan>,
    pub(super) blamed: BTreeMap<Error, Vec<usize>>,
    pub(super) doubtful: BTreeSet<usize>,
}

impl Attempt {
    fn refuse(&self, certain: &BTreeMap<Error, Vec<usize>>, refused: &mut Refused) -> bool {
        let mut found: BTreeMap<&Edge, (&Loan, Vec<&Error>)> = BTreeMap::new();
        for (error, loans) in &self.blamed {
            if certain.contains_key(error) {
                continue;
            }
            for loan in loans.iter().filter_map(|at| self.loans.get(*at)) {
                found
                    .entry(&loan.edge)
                    .or_insert((loan, Vec::new()))
                    .1
                    .push(error);
            }
        }
        let before = refused.len();
        for (edge, (loan, errors)) in found {
            let own = errors.iter().find(|(path, ..)| *path == loan.candidate);
            let Some((path, range, text)) = own.or_else(|| errors.first()) else {
                continue;
            };
            refused
                .entry(edge.clone())
                .or_insert_with(|| Reason::Misfit {
                    candidate: loan.candidate.clone(),
                    path: path.clone(),
                    line: range.start_line,
                    message: text.clone(),
                    others: errors.len() - 1,
                });
        }
        for loan in self.doubtful.iter().filter_map(|at| self.loans.get(*at)) {
            let candidate = loan.candidate.clone();
            let refused = refused.entry(loan.edge.clone());
            refused.or_insert(Reason::Untaken(candidate));
        }
        refused.len() > before
    }
}

pub(super) fn lint(
    files: &impl Files,
    workspace: &Workspace,
    notices: &[Notice],
    guess: &Guess<'_>,
) -> Result<Report, String> {
    let slots: Vec<Slot> = slots(workspace);
    let run = |refused: &Refused| {
        attempt(
            files,
            workspace,
            &slots,
            notices.to_vec(),
            Some((guess, refused)),
        )
    };
    let mut refused = Refused::new();
    let mut tried = run(&refused)?;
    let is_blamed = !tried.blamed.values().all(Vec::is_empty);
    if !is_blamed && tried.doubtful.is_empty() {
        return Ok(tried.report);
    }
    let certain = if is_blamed {
        let edges = tried.loans.iter().map(|loan| loan.edge.clone());
        run(&edges.map(|edge| (edge, Reason::Absent)).collect())?.blamed
    } else {
        BTreeMap::new()
    };
    for _ in 0..MAX_ROUNDS {
        if !tried.refuse(&certain, &mut refused) {
            break;
        }
        tried = run(&refused)?;
    }
    Ok(tried.report)
}
