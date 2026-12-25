use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use sqruff_lib_core::dialects::init::DialectKind;

use super::config::{self, Settings};
use super::dialect::{self, Choice, Sign, Signs};
use super::fixed::{BYTE_ORDER_MARK, Setup, Unparsed, Use};
use super::{lexer, pieces, template};
use crate::fmt::Left;

const MOST_OTHERS: usize = 4;
const LARGEST_READ_ANOTHER_WAY: usize = 64 * 1024;

pub(super) struct Reader<'a> {
    pub(super) path: &'a Path,
    pub(super) text: &'a str,
    pub(super) settings: Settings,
    pub(super) used_for: Use,
}

struct Attempts<'a, T> {
    reader: &'a Reader<'a>,
    settings: Settings,
    signs: &'a Signs,
    read: &'a dyn Fn(&Setup, &Settings) -> Result<T>,
    failure: &'a dyn Fn(&Setup, &T) -> Option<Unparsed>,
    is_set: bool,
    is_a_guess: bool,
    certain: RefCell<HashMap<DialectKind, bool>>,
    other_readings: RefCell<HashMap<DialectKind, bool>>,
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
    (may_have_parameters && dialect::is_postgres_of_sqlc(path))
        .then(|| config::with_at_parameters(settings.clone()))
}

fn ends_strings_elsewhere(dialect: DialectKind) -> Unparsed {
    Unparsed::of(format!(
        "could not be read with certainty: a string with `\\'` or `\\\"` in it ends elsewhere as {} SQL than in other dialects",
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
            Err(error) => Err(error.downcast::<Left>()?.0.into()),
        })
    }

    fn is_certain(&self, dialect: DialectKind) -> bool {
        let known = self.certain.borrow().get(&dialect).copied();
        known.unwrap_or_else(|| {
            let text = self.reader.text.trim_start_matches(BYTE_ORDER_MARK);
            let is_certain = !lexer::with_other_strings(text, dialect).any(|(other, string)| {
                !lexer::has_only_whole_strings(text, dialect)
                    || lexer::has_a_stray_backslash(text, other)
                    || self.can_be_read_as(other, text, string)
            });
            _ = self.certain.borrow_mut().insert(dialect, is_certain);
            is_certain
        })
    }

    fn can_be_read_as(&self, dialect: DialectKind, text: &str, string: usize) -> bool {
        let known = self.other_readings.borrow().get(&dialect).copied();
        known.unwrap_or_else(|| {
            let line = 1 + text.get(..string).unwrap_or_default().matches('\n').count();
            let text = &lexer::with_plain_strings(text, dialect);
            let choice = Choice::plain(dialect, false);
            let more = || {
                let settings = config::guess(Settings::new(), &choice);
                Setup::of(config::read_more(settings), text, Use::Lint).ok()
            };
            let reads = |setup: &Setup| {
                let statement = pieces::statement_at(text, setup.syntax(), line);
                let parses = |text: &str| setup.parses(self.reader.path, text);
                let is_small = |text: &str| text.len() <= LARGEST_READ_ANOTHER_WAY;
                !is_small(statement) || (parses(statement) && (!is_small(text) || parses(text)))
            };
            let can = lexer::closes_its_brackets(text, dialect)
                && (Setup::plain(&choice).is_some_and(|setup| reads(&setup))
                    || more().is_some_and(|setup| reads(&setup)));
            _ = self.other_readings.borrow_mut().insert(dialect, can);
            can
        })
    }

    fn dialect_of(&self, choice: Option<&Choice>) -> Option<DialectKind> {
        let as_ansi = self.is_a_guess.then_some(DialectKind::Ansi);
        choice.map(|choice| choice.dialect).or(as_ansi)
    }

    fn is_certain_with_covers(&self, choice: Option<&Choice>) -> bool {
        let text = self.reader.text.trim_start_matches(BYTE_ORDER_MARK);
        let is_settled = choice.is_some() && dialect::is_settled(self.signs);
        is_settled
            || self
                .dialect_of(choice)
                .is_none_or(|dialect| !lexer::has_strings_of_another_dialect(text, dialect))
    }

    fn settings_for(&self, choice: Option<&Choice>) -> Settings {
        let Some(choice) = choice else {
            return self.settings.clone();
        };
        let settings = config::guess(self.reader.settings.clone(), choice);
        let settings = config::with_signs_of_a_hash(settings, self.signs);
        if self.reader.used_for == Use::Fix {
            return config::with_signs_of_clickhouse(settings, self.signs);
        }
        settings
    }

    fn read_more(&mut self, choice: Option<&Choice>) -> Result<Option<T>> {
        let settings = config::read_more(self.settings_for(choice));
        let dialect = self.dialect_of(choice);
        if dialect.is_some_and(|dialect| !self.is_certain(dialect)) {
            return Ok(None);
        }
        self.read_further(choice, settings, |_, _| true)
    }

    fn read_with_covers(&mut self, choice: Option<&Choice>) -> Result<Option<T>> {
        let settings = config::with_covers(self.settings_for(choice));
        if !self.is_certain_with_covers(choice) {
            return Ok(None);
        }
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
        if self.reader.is_too_large_as_a_whole() {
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

    fn search(&mut self, failed: &Unparsed) -> Result<Found<T>> {
        let signs = self.signs;
        if let Some(found) = self.search_whole(failed)? {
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

    fn search_whole(&mut self, failed: &Unparsed) -> Result<Found<T>> {
        let signs = self.signs;
        for choice in &signs.choices {
            if !self.is_certain(choice.dialect) {
                let reason = ends_strings_elsewhere(choice.dialect);
                drop(self.reasons.insert(choice.dialect, reason));
                continue;
            }
            match self.read(&self.settings_for(Some(choice)))? {
                Ok(result) => return Ok(Some((result, Some(choice.clone())))),
                Err(reason) => drop(self.reasons.insert(choice.dialect, reason)),
            }
        }
        let line = failed.line().unwrap_or(1);
        let tries_others = !self.is_set && !failed.too_large;
        let has_signs = !signs.choices.is_empty();
        if tries_others
            && !has_signs
            && let Some(found) = self.read_as_another(line)?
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
            && let Some(found) = self.read_as_another(line)?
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

    fn read_as_another(&self, line: usize) -> Result<Found<T>> {
        for choice in self.reader.others(self.signs, line) {
            if !self.is_certain(choice.dialect) {
                continue;
            }
            if let Ok(result) = self.read(&self.settings_for(Some(&choice)))? {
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
            settings,
            used_for,
        } = self;
        dialect::forget(path);
        let is_set = config::sets_dialect(settings) || config::names_dialect(text);
        let is_early =
            !is_set && (*used_for == Use::Fix || memchr::memchr(b'#', text.as_bytes()).is_some());
        let early = is_early.then(|| dialect::choices(path, text));
        let settings = if is_set {
            settings.clone()
        } else {
            config::without_a_dialect(settings.clone(), early.as_ref(), *used_for)
        };
        let (result, failed) = self.once(&settings, &read, &failure)?;
        let signs = match early {
            Some(signs) => signs,
            None if is_set || failed.is_none() => Signs::none(),
            None => dialect::choices(path, text),
        };
        let mut attempts = Attempts {
            reader: self,
            settings,
            signs: &signs,
            read: &read,
            failure: &failure,
            is_set,
            is_a_guess: false,
            certain: RefCell::default(),
            other_readings: RefCell::default(),
            reasons: HashMap::new(),
            furthest: None,
        };
        let Some(failed) = failed else {
            let is_misread =
                Setup::of(attempts.settings.clone(), text, *used_for)?.splits_a_tag(text);
            let covered = is_misread.then(|| attempts.read_with_covers(None));
            return Ok((covered.transpose()?.flatten().unwrap_or(result), None));
        };
        let first = signs.choices.first();
        let sign = first.map_or(Sign::Syntax, |choice| choice.sign);
        attempts.is_a_guess = !is_set && sign != Sign::Proof;
        if let Some((result, choice)) = attempts.search(&failed)? {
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
        let reason = attempts.reason(tried)?.unwrap_or(failed);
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

    fn is_too_large_as_a_whole(&self) -> bool {
        self.used_for == Use::Format && self.text.len() > pieces::LARGEST_WHOLE
    }

    fn others(&self, signs: &Signs, line: usize) -> impl Iterator<Item = Choice> {
        let reads_the_statement = move |choice: &Choice| {
            let setup = if config::sets_templater(&self.settings) {
                Setup::of(
                    config::guess(self.settings.clone(), choice),
                    self.text,
                    Use::Lint,
                )
                .ok()
            } else {
                Setup::plain(choice)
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
