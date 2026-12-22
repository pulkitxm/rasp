use std::collections::HashSet;
use std::path::Path;

use crate::comment_config::CommentConfig;
use crate::config::Config;
use crate::cop::{CopDef, Offense, Options, Status};
use crate::cops::{self, AllCops};
use crate::file::SourceFile;
use crate::meaning::fingerprint;
use crate::parse::{SyntaxError, parse};
use crate::source::Source;
use crate::team::{Pass, pass};

const MAX_ITERATIONS: usize = 200;

#[derive(Clone, Copy, Debug, Default)]
pub struct Request<'r> {
    pub only: &'r [&'r str],
    pub except: &'r [&'r str],
    pub options: Options,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Syntax(SyntaxError),
    BrokenByCorrection(SyntaxError),
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub offenses: Vec<Offense>,
    pub output: Option<String>,
    pub endless: Option<Vec<&'static str>>,
    pub same_meaning: bool,
}

fn names_cop(names: &[&str], cop: &CopDef) -> bool {
    names
        .iter()
        .any(|name| *name == cop.name || *name == cop.department())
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
            && config.cop_relevant_file(cop.name, Path::new(path))
            && (comments.opt_in.iter().any(|name| name == cop.name)
                || ((request.only.contains(&cop.name) || config.status(cop.name).is_true())
                    && (cop.min_ruby..=cop.max_ruby).contains(&ruby)))
    })
    .collect()
}

fn inspect_once(
    path: &str,
    text: &str,
    config: &Config,
    request: Request<'_>,
) -> Result<(Pass, u64), SyntaxError> {
    let src = Source::new(path, text.to_owned());
    let parsed = parse(&src, config.target_ruby_version());
    if let Some(error) = parsed.error {
        return Err(error);
    }
    let file = SourceFile::new(&src, Some(&parsed.tree), &parsed.tokens, &parsed.comments);
    let disabled = || {
        cops::names()
            .iter()
            .copied()
            .filter(|name| !config.status(name).is_true())
            .collect()
    };
    let forced = request.only.contains(&"Lint/RedundantCopDisableDirective");
    let comments = CommentConfig::new(&file, &AllCops, &disabled, forced);
    let defs = relevant_cops(cops::ported(), path, config, &comments, request);
    let meaning = fingerprint(file.root);
    let pass = pass(&file, &defs, config, &comments, request.options);
    Ok((pass, meaning))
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
    let mut seen: Vec<String> = Vec::new();
    let mut found: Vec<Vec<Offense>> = Vec::new();
    let mut output: Option<String> = None;
    let mut endless = None;
    let mut meanings = Vec::new();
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
        let (pass, meaning) = inspect_once(path, current, config, request).map_err(|error| {
            if seen.is_empty() {
                Error::Syntax(error)
            } else {
                Error::BrokenByCorrection(error)
            }
        })?;
        meanings.push(meaning);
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
    let mut keys = HashSet::new();
    let mut offenses: Vec<_> = found
        .into_iter()
        .flatten()
        .filter(|o| keys.insert((o.line, o.column, o.cop, o.message.clone(), o.severity)))
        .collect();
    offenses.sort_by(Offense::order);
    Ok(Outcome {
        offenses,
        output,
        endless,
        same_meaning: meanings.first() == meanings.last(),
    })
}
