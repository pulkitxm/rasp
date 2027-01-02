use std::path::Path;

use rustc_hash::FxHashSet;

use crate::comment_config::CommentConfig;
use crate::config::{Config, slashes};
use crate::cop::{CopDef, Cx, Failure, Offense, Options, Severity, Status};
use crate::cops;
use crate::cops::lint::{redundant_cop_disable_directive, syntax};
use crate::directive::may_have_directives;
use crate::encoding::EncodingError;
use crate::file::SourceFile;
use crate::meaning::{fingerprint, fingerprint_of_comments};
use crate::parse::{SyntaxError, parse};
use crate::source::{Range, Source};
use crate::stack::on_large_stack;
use crate::team::{Pass, SCRIPT_PERMISSION, pass};

const MAX_ITERATIONS: usize = 200;

#[derive(Clone, Copy, Debug, Default)]
pub struct Request<'r> {
    pub only: &'r [&'r str],
    pub except: &'r [&'r str],
    pub options: Options,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Syntax(Vec<SyntaxError>),
    BrokenByCorrection(Vec<SyntaxError>),
    Config(String),
    Encoding(String),
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub offenses: Vec<Offense>,
    pub output: Option<String>,
    pub endless: Option<Vec<&'static str>>,
    pub same_meaning: bool,
    pub same_comments: bool,
    pub make_executable: bool,
    pub failures: Vec<Failure>,
}

#[derive(Debug, Default)]
pub struct Linted {
    pub offenses: Vec<Offense>,
    pub failures: Vec<Failure>,
}

fn names_cop(names: &[&str], cop: &CopDef) -> bool {
    names
        .iter()
        .any(|name| *name == cop.name || *name == cop.department())
}

fn follows_style_guide(cop: &CopDef, config: &Config, request: Request<'_>) -> bool {
    let is_asked_for = config
        .all_cops()
        .get("StyleGuideCopsOnly")
        .is_some_and(crate::config::Value::truthy);
    !is_asked_for || !request.only.is_empty() || config.for_cop(cop.name).truthy("StyleGuide")
}

fn enabled_cops(
    defs: impl Iterator<Item = &'static CopDef>,
    config: &Config,
    request: Request<'_>,
) -> impl Iterator<Item = &'static CopDef> {
    defs.filter(move |cop| {
        !names_cop(request.except, cop)
            && (request.only.is_empty() || names_cop(request.only, cop))
            && follows_style_guide(cop, config, request)
            && (request.only.contains(&cop.name) || config.status(cop.name).is_true())
    })
}

#[must_use]
pub fn relevant_cops(
    defs: impl Iterator<Item = &'static CopDef>,
    path: &str,
    config: &Config,
    comments: &CommentConfig<'_>,
    request: Request<'_>,
) -> Vec<&'static CopDef> {
    let ruby = config.target_ruby_version();
    defs.filter(|cop| {
        !names_cop(request.except, cop)
            && (request.only.is_empty() || names_cop(request.only, cop))
            && follows_style_guide(cop, config, request)
            && (comments.opt_in.iter().any(|name| name == cop.name)
                || ((request.only.contains(&cop.name) || config.status(cop.name).is_true())
                    && (cop.min_ruby..=cop.max_ruby).contains(&ruby)))
            && config.cop_relevant_file(cop.name, Path::new(path))
    })
    .collect()
}

struct Session<'r> {
    path: &'r str,
    config: &'r Config,
    request: Request<'r>,
    meanings: Vec<(u64, u64)>,
    make_executable: bool,
    failures: Vec<Failure>,
}

struct Round {
    offenses: Vec<Offense>,
    output: Option<String>,
    endless: Option<Vec<&'static str>>,
}

const CHECK: &str = "Lint/RedundantCopDisableDirective";

impl Session<'_> {
    fn with_file<T>(
        &self,
        text: &str,
        visit: impl for<'a> FnOnce(&'a SourceFile<'a>, &'a CommentConfig<'a>, &'a Config) -> T,
    ) -> Result<T, Vec<SyntaxError>> {
        let mut src = Source::new(self.path, text.to_owned());
        src.heredocs_like_ruby = self.request.options.keep_code;
        src.has_standard_directives = self.config.has_extension("standard");
        let parsed = parse(&src, self.config.target_ruby_version());
        if !parsed.is_valid() {
            return Err(parsed.errors);
        }
        let file = SourceFile::new(&src, Some(&parsed.tree), &parsed.tokens, &parsed.comments);
        let comments = CommentConfig::new(&file, self.config.registry(), self.config);
        Ok(visit(&file, &comments, self.config))
    }

    fn keeps(&self, part: impl Fn((u64, u64)) -> u64) -> bool {
        let part_of = |meaning: Option<&(u64, u64)>| meaning.copied().map(&part);
        part_of(self.meanings.first()) == part_of(self.meanings.last())
    }

    fn inspect(&mut self, text: &str, keep_valid: bool) -> Result<Pass, Vec<SyntaxError>> {
        let (mut pass, meaning) = self.with_file(text, |file, comments, config| {
            let request = self.request;
            let defs = relevant_cops(
                cops::ported_for(config),
                self.path,
                config,
                comments,
                request,
            );
            let pass = pass(file, &defs, config, comments, request.options, keep_valid);
            let meaning = (
                fingerprint(file.root),
                fingerprint_of_comments(&file.comments),
            );
            (pass, meaning)
        })?;
        self.meanings.push(meaning);
        if self.make_executable {
            pass.offenses
                .retain(|offense| offense.cop != SCRIPT_PERMISSION);
        }
        self.make_executable |= pass.make_executable;
        self.failures = std::mem::take(&mut pass.failures);
        Ok(pass)
    }

    fn correct(&mut self, text: &str) -> Result<Round, Error> {
        let mut seen: Vec<String> = Vec::new();
        let mut found: Vec<Vec<Offense>> = Vec::new();
        let mut output: Option<String> = None;
        let mut endless = None;
        loop {
            let current = output.as_deref().unwrap_or(text);
            if let Some(start) = seen.iter().position(|earlier| earlier == current) {
                endless = Some(cops_in(&found[start..]));
                break;
            }
            if seen.len() == MAX_ITERATIONS {
                endless = Some(cops_in(&found[seen.len() - 1..]));
                break;
            }
            let is_first = self.meanings.is_empty();
            let mut inspected = self.inspect(current, false);
            if inspected.is_err()
                && self.request.options.keep_code
                && let Some(before) = seen.pop()
            {
                _ = found.pop();
                _ = self.meanings.pop();
                inspected = self.inspect(&before, true);
                output = (before != text).then_some(before);
            }
            let pass = inspected.map_err(|error| {
                if is_first {
                    Error::Syntax(error)
                } else {
                    Error::BrokenByCorrection(error)
                }
            })?;
            let current = output.as_deref().unwrap_or(text);
            seen.push(current.to_owned());
            if let Some(last) = found.last_mut() {
                last.retain(|offense| offense.status == Status::Corrected);
            }
            found.push(pass.offenses);
            match pass.corrected {
                Some(corrected) => output = Some(corrected),
                None => break,
            }
        }
        Ok(Round {
            offenses: unique(found.into_iter().flatten()),
            output,
            endless,
        })
    }

    fn redundant_directives(&self, text: &str, offenses: &[Offense]) -> Result<Pass, Error> {
        let open: Vec<_> = offenses
            .iter()
            .filter(|offense| offense.status != Status::Corrected)
            .cloned()
            .collect();
        self.with_file(text, |file, comments, config| {
            let request = self.request;
            let def = &redundant_cop_disable_directive::COP;
            let defs = std::iter::once(def);
            if relevant_cops(defs, self.path, config, comments, request).is_empty() {
                return Pass::default();
            }
            let cx = Cx::new(file, def, config, comments, request.options);
            redundant_cop_disable_directive::check(&cx, &open, request.except);
            let (offenses, corrector, failures) = cx.finish();
            Pass {
                offenses,
                corrected: (request.options.autocorrect && !corrector.is_empty())
                    .then(|| corrector.process()),
                make_executable: false,
                failures,
            }
        })
        .map_err(Error::BrokenByCorrection)
    }
}

fn unique(offenses: impl Iterator<Item = Offense>) -> Vec<Offense> {
    let mut keys = FxHashSet::default();
    offenses
        .filter(|o| keys.insert((o.line, o.column, o.cop, o.message.clone(), o.severity)))
        .collect()
}

fn cops_in(offenses: &[Vec<Offense>]) -> Vec<&'static str> {
    let mut names: Vec<_> = offenses.iter().flatten().map(|o| o.cop).collect();
    names.sort_unstable();
    names.dedup();
    names
}

pub fn run(
    path: &str,
    text: &str,
    config: &Config,
    request: Request<'_>,
) -> Result<Outcome, Error> {
    let outcome = run_here(path, text, config, request);
    if let Err(Error::Syntax(errors) | Error::BrokenByCorrection(errors)) = &outcome
        && errors.iter().any(SyntaxError::is_too_deep)
        && let Some(outcome) = on_large_stack(|| run_here(path, text, config, request))
    {
        return outcome;
    }
    outcome
}

fn run_here(
    path: &str,
    text: &str,
    config: &Config,
    request: Request<'_>,
) -> Result<Outcome, Error> {
    for cop in enabled_cops(cops::ported_for(config), config, request) {
        (cop.validate)(config.for_badge(cop.name)).map_err(Error::Config)?;
    }
    let path = slashes(Path::new(path));
    let mut session = Session {
        path: &path,
        config,
        request,
        meanings: Vec::new(),
        make_executable: false,
        failures: Vec::new(),
    };
    let Round {
        mut offenses,
        mut output,
        mut endless,
    } = session.correct(text)?;
    let checks_directives = request.only.is_empty()
        && ![CHECK, "RedundantCopDisableDirective", "Lint"]
            .iter()
            .any(|name| request.except.contains(name));
    let mut seen = FxHashSet::from_iter([output.clone().unwrap_or_else(|| text.to_owned())]);
    while checks_directives && endless.is_none() {
        let current = output.as_deref().unwrap_or(text);
        if !may_have_directives(current, config.has_extension("standard")) {
            break;
        }
        let pass = session.redundant_directives(current, &offenses)?;
        offenses.extend(pass.offenses);
        let Some(corrected) = pass.corrected else {
            break;
        };
        let round = session.correct(&corrected)?;
        offenses.retain(|offense| offense.status == Status::Corrected);
        offenses = unique(offenses.into_iter().chain(round.offenses));
        endless = round.endless;
        let next = round.output.unwrap_or(corrected);
        output = Some(next.clone());
        if !seen.insert(next) {
            break;
        }
    }
    offenses.sort_by(Offense::order);
    Ok(Outcome {
        offenses,
        output: output.filter(|output| output != text),
        endless,
        same_meaning: session.keeps(|(code, _)| code),
        same_comments: session.keeps(|(_, comments)| comments),
        make_executable: session.make_executable,
        failures: session.failures,
    })
}

fn syntax_offense(at: Range<'_>, message: String) -> Offense {
    Offense {
        cop: syntax::COP.name,
        begin: at.begin_pos(),
        end: at.end_pos(),
        line: at.line(),
        column: at.column(),
        last_line: at.last_line(),
        last_column: at.last_column(),
        message,
        severity: Severity::Fatal,
        status: Status::Unsupported,
    }
}

fn syntax_offenses(source: &Source, errors: Vec<SyntaxError>, version: u16) -> Vec<Offense> {
    let mut seen = FxHashSet::default();
    let mut offenses: Vec<_> = errors
        .into_iter()
        .filter(|error| seen.insert((error.begin, error.end)))
        .map(|error| {
            let range = source.range(error.begin as usize, error.end as usize);
            if error.is_too_deep() {
                return syntax_offense(range, error.message);
            }
            let message = format!(
                "{}\n(Using Ruby {}.{} parser; configure using `TargetRubyVersion` parameter, \
                 under `AllCops`)",
                error.message,
                version / 10,
                version % 10
            );
            syntax_offense(range, message)
        })
        .collect();
    offenses.sort_by(Offense::order);
    offenses
}

pub fn lint(path: &str, bytes: Vec<u8>, config: &Config) -> Result<Linted, Error> {
    let path = &slashes(Path::new(path));
    let source = match Source::decode(path, bytes) {
        Ok(source) => source,
        Err(error @ EncodingError::Unsupported(_)) => {
            return Err(Error::Encoding(error.to_string()));
        }
        Err(error) => {
            let source = Source::new(path, String::new());
            let mut message = format!("{}.", error.to_string().to_lowercase());
            message[..1].make_ascii_uppercase();
            return Ok(Linted {
                offenses: vec![syntax_offense(source.range(0, 0), message)],
                failures: Vec::new(),
            });
        }
    };
    match run(path, &source.raw, config, Request::default()) {
        Ok(mut outcome) => {
            outcome
                .offenses
                .retain(|offense| offense.status != Status::Disabled);
            for offense in &mut outcome.offenses {
                config.annotate(offense.cop, &mut offense.message);
            }
            Ok(Linted {
                offenses: outcome.offenses,
                failures: outcome.failures,
            })
        }
        Err(Error::Syntax(errors)) => Ok(Linted {
            offenses: syntax_offenses(&source, errors, config.target_ruby_version()),
            failures: Vec::new(),
        }),
        Err(error) => Err(error),
    }
}
