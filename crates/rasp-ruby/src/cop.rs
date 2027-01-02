use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::Deref;

use crate::ast::Node;
use crate::comment_config::CommentConfig;
use crate::config::{Config, CopConfig};
use crate::cover::Cover;
use crate::file::SourceFile;
use crate::kind::Kind;
use crate::rewriter::{Corrector, Ranged};
use crate::source::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Info,
    Refactor,
    Convention,
    Warning,
    Error,
    Fatal,
}

impl Severity {
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "info" | "I" => Self::Info,
            "refactor" | "R" => Self::Refactor,
            "convention" | "C" => Self::Convention,
            "warning" | "W" => Self::Warning,
            "error" | "E" => Self::Error,
            "fatal" | "F" => Self::Fatal,
            _ => return None,
        })
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Refactor => "refactor",
            Self::Convention => "convention",
            Self::Warning => "warning",
            Self::Error => "error",
            Self::Fatal => "fatal",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    Uncorrected,
    Unsupported,
    Corrected,
    Disabled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offense {
    pub cop: &'static str,
    pub begin: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
    pub last_line: usize,
    pub last_column: usize,
    pub message: String,
    pub severity: Severity,
    pub status: Status,
}

impl Offense {
    fn key(&self) -> (usize, usize, &str, &str, Severity) {
        (
            self.line,
            self.column,
            self.cop,
            &self.message,
            self.severity,
        )
    }

    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        self.key() == other.key()
    }

    #[must_use]
    pub fn order(&self, other: &Self) -> std::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

pub type BoxCop<'a> = Box<dyn Cop<'a> + 'a>;

#[derive(Clone, Copy, Debug)]
pub struct CopDef {
    pub name: &'static str,
    pub ported: bool,
    pub kinds: &'static [Kind],
    pub after: &'static [Kind],
    pub methods: &'static [&'static str],
    pub min_ruby: u16,
    pub max_ruby: u16,
    pub autocorrect: bool,
    pub may_change_code: bool,
    pub incompatible: &'static [&'static str],
    pub validate: fn(&CopConfig) -> Result<(), String>,
    pub make: for<'a> fn(&Cx<'a>) -> BoxCop<'a>,
}

struct Nothing;
impl Cop<'_> for Nothing {}

fn make_nothing<'a>(_: &Cx<'a>) -> BoxCop<'a> {
    Box::new(Nothing)
}

impl CopDef {
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            ported: true,
            kinds: &[],
            after: &[],
            methods: &[],
            min_ruby: 0,
            max_ruby: u16::MAX,
            autocorrect: false,
            may_change_code: false,
            incompatible: &[],
            validate: |_| Ok(()),
            make: make_nothing,
        }
    }

    #[must_use]
    pub fn department(&self) -> &'static str {
        self.name.rsplit_once('/').map_or("", |(dept, _)| dept)
    }
}

pub trait Cop<'a> {
    fn on_new_investigation(&mut self, _cx: &Cx<'a>) {}
    fn on_node(&mut self, _node: Node<'a>, _cx: &Cx<'a>) {}
    fn after_node(&mut self, _node: Node<'a>, _cx: &Cx<'a>) {}
    fn on_investigation_end(&mut self, _cx: &Cx<'a>) {}
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub autocorrect: bool,
    pub safe: bool,
    pub ignore_disable_comments: bool,
    pub stdin: bool,
    pub keep_code: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Failure {
    pub cop: &'static str,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug)]
pub struct Cx<'a> {
    pub file: &'a SourceFile<'a>,
    pub def: &'static CopDef,
    pub config: &'a CopConfig,
    pub all: &'a Config,
    pub comment_config: &'a CommentConfig<'a>,
    pub ruby: u16,
    options: Options,
    correcting: bool,
    offenses: RefCell<Vec<Offense>>,
    reported: RefCell<Cover>,
    seen: RefCell<HashSet<(u32, u32)>>,
    corrector: RefCell<Corrector<'a>>,
    aborted: Cell<bool>,
    failures: RefCell<Vec<Failure>>,
    ignored: RefCell<HashSet<u32>>,
    ignored_ranges: RefCell<Cover>,
}

impl<'a> Deref for Cx<'a> {
    type Target = SourceFile<'a>;
    fn deref(&self) -> &Self::Target {
        self.file
    }
}

type Fix<'a, 'f> = Box<dyn FnOnce(&mut Corrector<'a>) + 'f>;

impl<'a> Cx<'a> {
    #[must_use]
    pub fn new(
        file: &'a SourceFile<'a>,
        def: &'static CopDef,
        all: &'a Config,
        comment_config: &'a CommentConfig<'a>,
        options: Options,
    ) -> Self {
        let config = all.for_badge(def.name);
        Self {
            file,
            def,
            config,
            all,
            comment_config,
            ruby: all.target_ruby_version(),
            options,
            correcting: is_correcting(def, config, options),
            offenses: RefCell::default(),
            reported: RefCell::default(),
            seen: RefCell::default(),
            corrector: RefCell::new(Corrector::new(file.src)),
            aborted: Cell::new(false),
            failures: RefCell::default(),
            ignored: RefCell::default(),
            ignored_ranges: RefCell::default(),
        }
    }

    #[must_use]
    pub const fn is_correcting(&self) -> bool {
        self.correcting
    }

    #[must_use]
    pub const fn is_stdin(&self) -> bool {
        self.options.stdin
    }

    #[must_use]
    pub const fn is_aborted(&self) -> bool {
        self.aborted.get()
    }

    pub fn abort(&self) {
        self.aborted.set(true);
    }

    pub(crate) fn resume(&self, at: Option<Node<'a>>) {
        if self.aborted.replace(false) {
            let place = at.map_or((1, 0), |node| (node.range().line(), node.range().column()));
            self.failures.borrow_mut().push(Failure {
                cop: self.def.name,
                line: place.0,
                column: place.1,
            });
        }
    }

    pub(crate) fn finish(self) -> (Vec<Offense>, Corrector<'a>, Vec<Failure>) {
        self.resume(None);
        (
            self.offenses.into_inner(),
            self.corrector.into_inner(),
            self.failures.into_inner(),
        )
    }

    fn loses_text(&self, range: Range<'a>, corrector: &Corrector<'a>) -> bool {
        if !self.keeps_code() || self.is_in_comment(range) {
            return false;
        }
        self.loses_code(&corrector.edits())
    }

    fn loses_code(&self, edits: &[(usize, usize, String)]) -> bool {
        self.loses_comment(edits)
            || (self.def.department() != "Layout" && self.loses_heredoc(edits))
    }

    fn is_in_comment(&self, range: Range<'a>) -> bool {
        let next = self
            .comments
            .partition_point(|comment| comment.range.begin_pos() <= range.begin_pos());
        self.comments[..next]
            .last()
            .is_some_and(|comment| range.begin_pos() < comment.range.end_pos())
    }

    fn loses_comment(&self, edits: &[(usize, usize, String)]) -> bool {
        let mut removed: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        for (begin, end, _) in edits {
            let first = self
                .comments
                .partition_point(|comment| comment.range.begin_pos() < *begin);
            for comment in self.comments[first..]
                .iter()
                .take_while(|comment| comment.range.begin_pos() < *end)
            {
                let text = comment.text().trim_end();
                let begin = comment.range.begin_pos();
                _ = removed.entry(text).or_default().insert(begin);
            }
        }
        removed.iter().any(|(comment, places)| {
            let inserted = edits.iter().map(|(_, _, text)| {
                text.match_indices(comment)
                    .map(|(at, _)| text[at + comment.len()..].trim_start_matches([' ', '\t']))
                    .filter(|rest| rest.is_empty() || rest.starts_with(['\r', '\n', '#']))
                    .count()
            });
            inserted.sum::<usize>() < places.len()
        })
    }

    fn loses_heredoc(&self, edits: &[(usize, usize, String)]) -> bool {
        let is_inserted = |part: &str| edits.iter().any(|(_, _, text)| text.contains(part));
        let is_removed = |part: Range<'_>| {
            edits
                .iter()
                .any(|(begin, end, _)| *begin <= part.begin_pos() && part.end_pos() <= *end)
        };
        edits.iter().any(|(begin, end, _)| {
            if begin == end {
                return false;
            }
            let heredocs = self.heredocs();
            let first = heredocs.partition_point(|heredoc| heredoc.terminator.end_pos() <= *begin);
            let leaves_its_text = heredocs[first..].iter().any(|heredoc| {
                *begin <= heredoc.opening.begin_pos()
                    && heredoc.opening.end_pos() <= *end
                    && !is_removed(heredoc.terminator)
                    && !is_inserted("<<")
            });
            if leaves_its_text {
                return true;
            }
            heredocs[first..]
                .iter()
                .take_while(|heredoc| heredoc.terminator.begin_pos() < *end)
                .any(|heredoc| {
                    let opening = heredoc.opening.source();
                    let is_gone = is_removed(heredoc.opening) && !is_inserted(opening);
                    !is_gone && !is_inserted(heredoc.text.source())
                })
        })
    }

    #[must_use]
    pub const fn keeps_code(&self) -> bool {
        self.options.keep_code
    }

    #[must_use]
    pub fn style(&self) -> &'a str {
        self.config.str("EnforcedStyle").unwrap_or_default()
    }

    #[must_use]
    pub fn is_style(&self, style: &str) -> bool {
        self.style() == style
    }

    pub fn offense(&self, at: impl Ranged<'a>, message: impl Into<String>) -> bool {
        self.report(at.as_range(), message.into(), None, None)
    }

    pub fn add(
        &self,
        at: impl Ranged<'a>,
        message: impl Into<String>,
        fix: impl FnOnce(&mut Corrector<'a>),
    ) -> bool {
        let mut corrector = Corrector::new(self.file.src);
        self.report(
            at.as_range(),
            message.into(),
            None,
            Some((&mut corrector, Box::new(fix))),
        )
    }

    pub fn add_severe(
        &self,
        at: impl Ranged<'a>,
        message: impl Into<String>,
        severity: Severity,
        fix: impl FnOnce(&mut Corrector<'a>),
    ) -> bool {
        let mut corrector = Corrector::new(self.file.src);
        self.report(
            at.as_range(),
            message.into(),
            Some(severity),
            Some((&mut corrector, Box::new(fix))),
        )
    }

    fn report(
        &self,
        range: Range<'a>,
        message: String,
        severity: Option<Severity>,
        fix: Option<(&mut Corrector<'a>, Fix<'a, '_>)>,
    ) -> bool {
        if self.aborted.get() || !self.seen.borrow_mut().insert((range.begin, range.end)) {
            return false;
        }
        let (line, last_line) = (range.line(), range.last_line());
        let enabled = self.is_enabled_at(range);
        let mut status = if enabled {
            Status::Unsupported
        } else {
            Status::Disabled
        };
        if enabled && let Some((corrector, fix)) = fix {
            fix(corrector);
            if corrector.error().is_some() || self.aborted.get() {
                self.abort();
                return false;
            }
            if !corrector.is_empty() && !self.loses_text(range, corrector) {
                if self.correcting {
                    if self.corrector.borrow_mut().merge(corrector).is_err() {
                        self.abort();
                        return false;
                    }
                    status = Status::Corrected;
                } else if self.is_correction_offered() {
                    status = Status::Uncorrected;
                }
            }
        }
        let severity = self
            .config
            .str("Severity")
            .and_then(Severity::parse)
            .or(severity)
            .unwrap_or_else(|| match self.def.department() {
                "Lint" | "Security" => Severity::Warning,
                "Metrics" => Severity::Refactor,
                _ => Severity::Convention,
            });
        let (begin, end) = (range.begin_pos(), range.end_pos());
        self.reported.borrow_mut().insert(begin, end);
        self.offenses.borrow_mut().push(Offense {
            cop: self.def.name,
            begin,
            end,
            line,
            column: range.column(),
            last_line,
            last_column: range.last_column(),
            message: self.src.restored(message),
            severity,
            status,
        });
        true
    }

    pub fn correct(&self, fix: impl FnOnce(&mut Corrector<'a>)) {
        if self.aborted.get() {
            return;
        }
        let mut corrector = Corrector::new(self.file.src);
        fix(&mut corrector);
        let is_whole = corrector.error().is_none();
        if is_whole && self.keeps_code() && self.loses_code(&corrector.edits()) {
            return;
        }
        if !is_whole || (self.correcting && self.corrector.borrow_mut().merge(&corrector).is_err())
        {
            self.abort();
        }
    }

    #[must_use]
    pub fn is_enabled_at(&self, range: Range<'a>) -> bool {
        self.options.ignore_disable_comments
            || self
                .comment_config
                .is_enabled_at(self.def.name, range.line(), range.last_line())
    }

    fn is_correction_offered(&self) -> bool {
        let asked = Options {
            autocorrect: true,
            safe: true,
            keep_code: true,
            ..self.options
        };
        is_correcting(self.def, self.config, asked)
    }

    #[must_use]
    pub fn has_offense_containing(&self, range: Range<'a>) -> bool {
        self.reported.borrow().contains_range(range)
    }

    #[must_use]
    pub fn has_offenses(&self) -> bool {
        !self.offenses.borrow().is_empty()
    }

    pub fn ignore_node(&self, node: Node<'a>) {
        self.ignored.borrow_mut().insert(node.id());
        let begin = node.begin_pos();
        let end = node
            .loc(crate::ast::LocKey::HeredocEnd)
            .map_or_else(|| node.end_pos(), Range::end_pos);
        self.ignored_ranges.borrow_mut().insert(begin, end);
    }

    #[must_use]
    pub fn is_ignored_node(&self, node: Node<'a>) -> bool {
        self.ignored.borrow().contains(&node.id())
    }

    #[must_use]
    pub fn is_part_of_ignored_node(&self, node: Node<'a>) -> bool {
        self.ignored_ranges.borrow().contains_range(node.range())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Autocorrect {
    Always,
    Contextual,
    Disabled,
}

fn autocorrect_setting(config: &CopConfig) -> Autocorrect {
    if config.bool("AutoCorrect") == Some(false) || config.str("AutoCorrect") == Some("disabled") {
        Autocorrect::Disabled
    } else if config.str("AutoCorrect") == Some("contextual") {
        Autocorrect::Contextual
    } else {
        Autocorrect::Always
    }
}

#[must_use]
pub fn is_correcting(def: &CopDef, config: &CopConfig, options: Options) -> bool {
    let safe = config.bool("Safe") != Some(false) && config.bool("SafeAutoCorrect") != Some(false);
    let is_layout = def.department() == "Layout";
    let keeps_code = is_layout
        || !(def.may_change_code || autocorrect_setting(config) == Autocorrect::Contextual);
    options.autocorrect
        && def.autocorrect
        && (keeps_code || !options.keep_code)
        && autocorrect_setting(config) != Autocorrect::Disabled
        && (!options.safe || safe)
}
