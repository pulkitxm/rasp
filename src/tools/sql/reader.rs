use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use sqruff_lib_core::dialects::init::DialectKind;

use super::config::{self, Settings};
use super::dialect::{self, Choice, Sign, Signs};
use super::fixed::{Setup, Unparsed, Use};
use super::{pieces, template};
use crate::fmt::Left;

const MOST_OTHERS: usize = 4;

pub(super) struct Reader<'a> {
    pub(super) path: &'a Path,
    pub(super) text: &'a str,
    pub(super) settings: Settings,
    pub(super) used_for: Use,
}

struct Attempts<'a, T, Read, Failure> {
    reader: &'a Reader<'a>,
    read: Read,
    failure: Failure,
    is_a_guess: bool,
    furthest: Option<Furthest>,
    result: std::marker::PhantomData<T>,
}

struct Furthest {
    line: usize,
    settings: Settings,
    dialect: Option<DialectKind>,
}

type Attempt<T> = std::result::Result<T, (Option<T>, Unparsed)>;

impl<T, Read, Failure> Attempts<'_, T, Read, Failure>
where
    Read: Fn(&Setup, &Settings) -> Result<T>,
    Failure: Fn(&Setup, &T) -> Option<Unparsed>,
{
    fn read(&self, settings: &Settings) -> Result<Attempt<T>> {
        let Reader { text, used_for, .. } = *self.reader;
        let setup = Setup::of(settings.clone(), text, used_for)?;
        Ok(match (self.read)(&setup, settings) {
            Ok(result) => match (self.failure)(&setup, &result) {
                None => Ok(result),
                Some(reason) => Err((Some(result), reason)),
            },
            Err(error) => Err((None, error.downcast::<Left>()?.0.into())),
        })
    }

    fn read_more(&mut self, choice: Option<&Choice>) -> Result<Option<T>> {
        let Reader {
            path,
            text,
            used_for,
            ..
        } = *self.reader;
        if self.reader.is_too_large_as_a_whole() {
            return Ok(None);
        }
        let settings = config::read_more(self.reader.settings_for(choice));
        let setup = Setup::of(settings.clone(), text, used_for)?;
        let Some(line) = setup.unread_line(path, text)? else {
            return Ok(self.read(&settings)?.ok());
        };
        let is_further = |most: &Furthest| self.is_a_guess && line > most.line;
        if self.furthest.as_ref().is_none_or(is_further) {
            self.furthest = Some(Furthest {
                line,
                settings,
                dialect: choice.map(|choice| choice.dialect),
            });
        }
        Ok(None)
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
            ..
        } = self;
        dialect::forget(path);
        let mut attempts = Attempts {
            reader: self,
            read,
            failure,
            is_a_guess: false,
            furthest: None,
            result: std::marker::PhantomData,
        };
        let is_set = config::sets_dialect(settings) || config::names_dialect(text);
        let (result, failed) = match attempts.read(settings)? {
            Ok(result) => return Ok((result, None)),
            Err((None, reason)) if !is_set => return Err(Left(reason.to_string()).into()),
            Err(failed) => failed,
        };
        let signs = if is_set {
            Signs::none()
        } else {
            dialect::choices(path, text)
        };
        let mut reasons = HashMap::new();
        for choice in &signs.choices {
            match attempts.read(&self.settings_for(Some(choice)))? {
                Ok(result) => return Ok(self.chose(result, choice)),
                Err((_, reason)) => drop(reasons.insert(choice.dialect, reason)),
            }
        }
        let sign = signs
            .choices
            .first()
            .map_or(Sign::Syntax, |choice| choice.sign);
        attempts.is_a_guess = !is_set && sign != Sign::Proof;
        let line = failed.line().unwrap_or(1);
        let tries_others = !is_set && !failed.too_large;
        let has_signs = !signs.choices.is_empty();
        if tries_others
            && !has_signs
            && let Some(found) = self.read_as_another(&attempts, &signs, line)?
        {
            return Ok(found);
        }
        for choice in &signs.choices {
            if let Some(result) = attempts.read_more(Some(choice))? {
                return Ok(self.chose(result, choice));
            }
        }
        if (is_set || attempts.is_a_guess)
            && let Some(result) = attempts.read_more(None)?
        {
            return Ok((result, None));
        }
        if tries_others
            && has_signs
            && let Some(found) = self.read_as_another(&attempts, &signs, line)?
        {
            return Ok(found);
        }
        let hint = template::hint(text);
        if tries_others && sign == Sign::Syntax && hint.is_none() {
            for choice in dialect::near(path, text, &signs) {
                if let Some(result) = attempts.read_more(Some(&choice))? {
                    return Ok(self.chose(result, &choice));
                }
            }
        }
        let first = signs.choices.first();
        let tried = attempts.furthest.as_ref().map_or_else(
            || {
                let first = first.filter(|_| self.is_too_large_as_a_whole());
                first.map(|choice| choice.dialect)
            },
            |furthest| furthest.dialect,
        );
        if !is_set {
            dialect::remember_failure(path, tried, first);
        }
        let more = match attempts.furthest.take() {
            Some(furthest) => attempts.read(&furthest.settings)?.err(),
            None => None,
        };
        let reason = more
            .map(|(_, reason)| reason)
            .filter(|reason| !reason.too_large)
            .or_else(|| reasons.remove(&tried?))
            .unwrap_or(failed);
        let reason = match hint {
            Some(hint) => reason.because(hint),
            None => reason,
        };
        match result {
            Some(result) => Ok((result, Some(reason))),
            None => Err(Left(reason.to_string()).into()),
        }
    }

    fn read_as_another<T, Read, Failure>(
        &self,
        attempts: &Attempts<'_, T, Read, Failure>,
        signs: &Signs,
        line: usize,
    ) -> Result<Option<(T, Option<Unparsed>)>>
    where
        Read: Fn(&Setup, &Settings) -> Result<T>,
        Failure: Fn(&Setup, &T) -> Option<Unparsed>,
    {
        for choice in self.others(signs, line) {
            if let Ok(result) = attempts.read(&self.settings_for(Some(&choice)))? {
                return Ok(Some(self.chose(result, &choice)));
            }
        }
        Ok(None)
    }

    fn chose<T>(&self, result: T, choice: &Choice) -> (T, Option<Unparsed>) {
        dialect::remember(self.path, choice.clone());
        (result, None)
    }

    fn settings_for(&self, choice: Option<&Choice>) -> Settings {
        let settings = self.settings.clone();
        let Some(Choice { dialect, sign, .. }) = choice else {
            return settings;
        };
        config::guess_dialect(settings, *dialect, *sign == Sign::Parser)
    }

    fn is_too_large_as_a_whole(&self) -> bool {
        self.used_for == Use::Format && self.text.len() > pieces::LARGEST_WHOLE
    }

    fn others(&self, signs: &Signs, line: usize) -> impl Iterator<Item = Choice> {
        let reads_the_statement = move |choice: &Choice| {
            let setup = if config::sets_templater(&self.settings) {
                Setup::of(self.settings_for(Some(choice)), self.text, Use::Lint).ok()
            } else {
                Setup::plain(choice.dialect)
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
