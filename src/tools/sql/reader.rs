use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use sqruff_lib_core::dialects::init::DialectKind;

use super::config::{self, Settings};
use super::dialect::{self, Choice, Sign, Signs};
use super::fixed::{BYTE_ORDER_MARK, Setup, Unparsed, Use};
use super::lexer::{self, OtherStrings};
use super::{pieces, template};
use crate::fmt::Left;
use crate::skipped::{NOT_PARSED, NOT_READ_WITH_CERTAINTY};

const MOST_OTHERS: usize = 4;
const MOST_STRINGS: usize = 8;
const LARGEST_READ_ANOTHER_WAY: usize = 64 * 1024;

pub(super) struct Reader<'a> {
    pub(super) path: &'a Path,
    pub(super) text: &'a str,
    pub(super) settings: Settings,
    pub(super) used_for: Use,
}

struct Attempts<'a, T> {
    reader: &'a Reader<'a>,
    read: &'a dyn Fn(&Setup, &Settings) -> Result<T>,
    failure: &'a dyn Fn(&Setup, &T) -> Option<Unparsed>,
    unchosen: Settings,
    is_set: bool,
    is_a_guess: bool,
    leaves_a_comment_open: bool,
    certain: RefCell<HashMap<DialectKind, bool>>,
    reasons: HashMap<DialectKind, Unparsed>,
    furthest: Option<Furthest>,
}

struct Furthest {
    line: usize,
    settings: Settings,
    dialect: Option<DialectKind>,
}

pub(super) fn with_parameters(path: &Path, text: &str, settings: &Settings) -> Option<Settings> {
    let may_have_parameters = (config::reads_postgres(settings) || config::names_dialect(text))
        && !config::sets_templater(settings)
        && memchr::memchr(b'@', text.as_bytes()).is_some();
    if may_have_parameters {
        dialect::ask_the_project(path);
    }
    (may_have_parameters && dialect::is_postgres_of_sqlc(path))
        .then(|| config::with_at_parameters(settings.clone()))
}

fn ends_strings_elsewhere(dialect: DialectKind) -> Unparsed {
    Unparsed::of(format!(
        "{NOT_READ_WITH_CERTAINTY}: a string with `\\'` or `\\\"` in it ends elsewhere as {} SQL than in other dialects",
        dialect.as_ref()
    ))
}

type Attempt<T> = std::result::Result<T, Unparsed>;

type Found<T> = Option<(T, Option<Choice>)>;

impl<T> Attempts<'_, T> {
    fn read(&self, settings: &Settings) -> Result<Attempt<T>> {
        Ok(match self.reader.once(settings, self.read, self.failure) {
            Ok((result, None)) => Ok(result),
            Ok((_, Some(reason))) => Err(reason),
            Err(error) => Err(Unparsed::of(error.downcast::<Left>()?.0)),
        })
    }

    fn settings_for(&self, choice: Option<&Choice>) -> Settings {
        choice.map_or_else(|| self.unchosen.clone(), |choice| self.reader.guess(choice))
    }

    fn is_certain(&self, dialect: DialectKind) -> bool {
        let known = self.certain.borrow().get(&dialect).copied();
        known.unwrap_or_else(|| {
            let text = self.reader.text.trim_start_matches(BYTE_ORDER_MARK);
            let others = lexer::with_other_strings(text, dialect);
            let is_certain = others.is_empty()
                || lexer::has_only_whole_strings(text, dialect)
                    && !others
                        .iter()
                        .any(|other| self.can_be_read_with(text, other));
            _ = self.certain.borrow_mut().insert(dialect, is_certain);
            is_certain
        })
    }

    fn can_be_read_with(&self, text: &str, other: &OtherStrings) -> bool {
        let dialect = other.dialect;
        let syntax = lexer::Syntax::new(dialect, false);
        if !lexer::closes_its_brackets(text, syntax) {
            return false;
        }
        if other.end_before_code {
            return true;
        }
        let text = &lexer::with_plain_strings(text, syntax);
        let mut statements: Vec<_> = other
            .starts
            .iter()
            .take(MOST_STRINGS)
            .map(|start| 1 + text.get(..*start).unwrap_or_default().matches('\n').count())
            .map(|line| pieces::statement_at(text, syntax, line))
            .filter(|statement| statement.len() <= LARGEST_READ_ANOTHER_WAY)
            .collect();
        statements.dedup();
        let reads = |setup: Arc<Setup>| {
            let mut statements = statements.iter();
            statements.all(|statement| setup.parses(self.reader.path, statement))
        };
        let more = || {
            let settings = config::guess_dialect(Settings::new(), dialect, false);
            Setup::of(config::read_more(settings), "", Use::Lint).ok()
        };
        statements.is_empty()
            || Setup::plain(dialect, false, None).is_some_and(reads)
            || more().is_some_and(reads)
    }

    fn read_more(&mut self, choice: Option<&Choice>) -> Result<Option<T>> {
        let settings = config::read_more(self.settings_for(choice));
        self.read_further(choice, settings, |_, _| true)
    }

    fn read_with_covers(&mut self, choice: Option<&Choice>) -> Result<Option<T>> {
        let settings = config::with_covers(self.settings_for(choice));
        self.read_further(choice, settings, Setup::has_covers)
    }

    fn read_further(
        &mut self,
        choice: Option<&Choice>,
        settings: Settings,
        helps: impl Fn(&Setup, &str) -> bool,
    ) -> Result<Option<T>> {
        let Reader {
            path,
            text,
            used_for,
            ..
        } = *self.reader;
        let as_ansi = self.is_a_guess.then_some(DialectKind::Ansi);
        let dialect = choice.map(|choice| choice.dialect).or(as_ansi);
        let is_uncertain = dialect.is_some_and(|dialect| !self.is_certain(dialect));
        if is_uncertain || self.reader.is_too_large_as_a_whole() {
            return Ok(None);
        }
        let settings = with_parameters(path, text, &settings).unwrap_or(settings);
        let setup = Setup::of(settings.clone(), text, used_for)?;
        if !helps(&setup, text) {
            return Ok(None);
        }
        let Some(line) = setup.unread_line(path, text)? else {
            return Ok(self.read(&settings)?.ok());
        };
        let is_refused = line == usize::MAX;
        let moves_on = self.is_a_guess || setup.uses_covers();
        let is_further = |most: &Furthest| moves_on && !is_refused && line > most.line;
        if self.furthest.as_ref().is_none_or(is_further) {
            self.furthest = Some(Furthest {
                line,
                settings,
                dialect: choice.map(|choice| choice.dialect),
            });
        }
        Ok(None)
    }

    fn search(&mut self, signs: &Signs, failed: &Unparsed) -> Result<Found<T>> {
        if let Some(found) = self.search_whole(signs, failed)? {
            return Ok(Some(found));
        }
        if failed.too_large {
            return Ok(None);
        }
        for choice in &signs.choices {
            if let Some(result) = self.read_with_covers(Some(choice))? {
                return Ok(Some((result, Some(choice.clone()))));
            }
        }
        if (self.is_set || self.is_a_guess)
            && let Some(result) = self.read_with_covers(None)?
        {
            return Ok(Some((result, None)));
        }
        Ok(None)
    }

    fn search_whole(&mut self, signs: &Signs, failed: &Unparsed) -> Result<Found<T>> {
        for choice in &signs.choices {
            if !self.is_certain(choice.dialect) {
                let reason = ends_strings_elsewhere(choice.dialect);
                drop(self.reasons.insert(choice.dialect, reason));
                continue;
            }
            match self.read(&self.reader.guess(choice))? {
                Ok(result) => return Ok(Some((result, Some(choice.clone())))),
                Err(reason) => drop(self.reasons.insert(choice.dialect, reason)),
            }
        }
        let line = failed.line().unwrap_or(1);
        let tries_others = !self.is_set && !failed.too_large && !self.leaves_a_comment_open;
        let has_signs = !signs.choices.is_empty();
        if tries_others
            && !has_signs
            && let Some(found) = self.read_as_another(signs, line)?
        {
            return Ok(Some(found));
        }
        for choice in &signs.choices {
            if let Some(result) = self.read_more(Some(choice))? {
                return Ok(Some((result, Some(choice.clone()))));
            }
        }
        if (self.is_set || self.is_a_guess)
            && let Some(result) = self.read_more(None)?
        {
            return Ok(Some((result, None)));
        }
        if tries_others
            && has_signs
            && let Some(found) = self.read_as_another(signs, line)?
        {
            return Ok(Some(found));
        }
        let Reader { path, text, .. } = *self.reader;
        let is_clear = signs
            .choices
            .first()
            .is_some_and(|choice| choice.sign != Sign::Syntax);
        if !tries_others || is_clear || template::hint(text).is_some() {
            return Ok(None);
        }
        for choice in dialect::near(path, text, signs) {
            if let Some(result) = self.read_more(Some(&choice))? {
                return Ok(Some((result, Some(choice))));
            }
        }
        Ok(None)
    }

    fn read_as_another(&self, signs: &Signs, line: usize) -> Result<Found<T>> {
        for choice in self.reader.others(signs, line) {
            if !self.is_certain(choice.dialect) {
                continue;
            }
            if let Ok(result) = self.read(&self.reader.guess(&choice))? {
                return Ok(Some((result, Some(choice))));
            }
        }
        Ok(None)
    }

    fn tried(&self, first: Option<&Choice>) -> Option<DialectKind> {
        let first = first.filter(|_| self.reader.is_too_large_as_a_whole());
        self.furthest.as_ref().map_or_else(
            || first.map(|choice| choice.dialect),
            |furthest| furthest.dialect,
        )
    }

    fn reason(mut self, tried: Option<DialectKind>) -> Result<Option<Unparsed>> {
        let more = match &self.furthest {
            Some(furthest) => self.read(&furthest.settings)?.err(),
            None => None,
        };
        let more = more.filter(|reason| !reason.too_large);
        Ok(more.or_else(|| self.reasons.remove(&tried?)))
    }
}

impl Reader<'_> {
    pub(super) fn read<T>(
        &self,
        read: impl Fn(&Setup, &Settings) -> Result<T>,
        failure: impl Fn(&Setup, &T) -> Option<Unparsed>,
    ) -> Result<(T, Option<Unparsed>)> {
        let Self {
            path,
            text,
            used_for,
            ..
        } = *self;
        dialect::forget(path);
        let is_set = config::sets_dialect(&self.settings) || config::names_dialect(text);
        let nests = lexer::has_a_comment_in_a_comment(text);
        let has_a_hash = memchr::memchr(b'#', text.as_bytes()).is_some();
        let needs_signs = used_for == Use::Fix || has_a_hash || nests;
        let signs = (!is_set && needs_signs).then(|| {
            dialect::ask_the_project(path);
            dialect::choices(path, text)
        });
        let settings = signs.as_ref().map_or_else(
            || self.settings.clone(),
            |signs| config::with_signs(self.settings.clone(), signs, used_for),
        );
        let unchosen = if is_set {
            settings.clone()
        } else {
            let has_signs = signs
                .as_ref()
                .is_some_and(|signs| !signs.choices.is_empty());
            config::without_a_dialect(settings.clone(), used_for == Use::Fix && has_signs)
        };
        let reader = Reader { settings, ..*self };
        let (result, mut failed) = reader.once(&unchosen, &read, &failure)?;
        let shown = signs.as_ref().filter(|_| nests);
        let shown = shown.and_then(|signs| {
            let first = signs.choices.first();
            signs.shown.or_else(|| first.map(|choice| choice.dialect))
        });
        let is_open = shown.is_some_and(|dialect| lexer::leaves_a_comment_open(text, dialect));
        if is_open {
            let reason = "a comment starts in a comment and is not closed";
            _ = failed.get_or_insert_with(|| Unparsed::of(format!("{NOT_PARSED}: {reason}")));
        }
        let mut attempts = Attempts {
            reader: &reader,
            read: &read,
            failure: &failure,
            unchosen,
            is_set,
            is_a_guess: false,
            leaves_a_comment_open: nests
                && lexer::leaves_a_comment_open(text, DialectKind::Postgres),
            certain: RefCell::default(),
            reasons: HashMap::new(),
            furthest: None,
        };
        let Some(failed) = failed else {
            let setup = Setup::of(attempts.unchosen.clone(), text, used_for)?;
            let is_misread = setup.splits_a_tag(text);
            let covered = is_misread.then(|| attempts.read_with_covers(None));
            return Ok((covered.transpose()?.flatten().unwrap_or(result), None));
        };
        let signs = signs.unwrap_or_else(|| {
            if is_set {
                Signs::none()
            } else {
                dialect::ask_the_project(path);
                dialect::choices(path, text)
            }
        });
        let first = signs.choices.first();
        let sign = first.map_or(Sign::Syntax, |choice| choice.sign);
        attempts.is_a_guess = !is_set && !is_open && sign != Sign::Proof;
        if let Some((result, choice)) = attempts.search(&signs, &failed)? {
            if let Some(choice) = choice {
                dialect::remember(path, choice);
            }
            return Ok((result, None));
        }
        let uncertain = first.filter(|first| !attempts.is_certain(first.dialect));
        let tried = uncertain.map_or_else(|| attempts.tried(first), |first| Some(first.dialect));
        if !is_set {
            dialect::remember_failure(path, tried, first);
        }
        let of_the_uncertain = uncertain.and_then(|first| attempts.reasons.remove(&first.dialect));
        let reason = match of_the_uncertain {
            Some(reason) => reason,
            None => attempts.reason(tried)?.unwrap_or(failed),
        };
        let reason = match template::hint(text) {
            Some(hint) => reason.because(hint),
            None => reason,
        };
        Ok((result, Some(reason)))
    }

    fn once<T>(
        &self,
        settings: &Settings,
        read: &dyn Fn(&Setup, &Settings) -> Result<T>,
        failure: &dyn Fn(&Setup, &T) -> Option<Unparsed>,
    ) -> Result<(T, Option<Unparsed>)> {
        let read = |settings: &Settings| -> Result<(T, Option<Unparsed>)> {
            let setup = Setup::of(settings.clone(), self.text, self.used_for)?;
            let result = read(&setup, settings)?;
            let failed = failure(&setup, &result);
            Ok((result, failed))
        };
        let Some(with_them) = with_parameters(self.path, self.text, settings) else {
            return read(settings);
        };
        let (result, failed) = read(&with_them)?;
        if failed.as_ref().is_some_and(|failed| !failed.too_large) {
            let without_them = read(settings)?;
            if without_them.1.is_none() {
                return Ok(without_them);
            }
        }
        Ok((result, failed))
    }

    fn guess(&self, choice: &Choice) -> Settings {
        config::guess(self.settings.clone(), choice)
    }

    fn is_too_large_as_a_whole(&self) -> bool {
        self.used_for == Use::Format && self.text.len() > pieces::LARGEST_WHOLE
    }

    fn others(&self, signs: &Signs, line: usize) -> impl Iterator<Item = Choice> {
        let reads_the_statement = move |choice: &Choice| {
            let setup = if config::sets_templater(&self.settings) {
                Setup::of(self.guess(choice), self.text, Use::Lint).ok()
            } else {
                Setup::plain(choice.dialect, choice.sign == Sign::Parser, signs.shown)
            };
            setup.is_some_and(|setup| {
                let statement = pieces::statement_at(self.text, setup.syntax(), line);
                setup.reads(self.path, statement)
            })
        };
        dialect::others(signs)
            .filter(reads_the_statement)
            .take(MOST_OTHERS)
    }
}
