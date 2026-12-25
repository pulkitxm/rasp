mod document;
mod parse;
mod run;

use super::super::tree::Kind;
use super::source::Source;
use crate::token::SyntaxError;
use document::DOCUMENT;
pub(super) use document::Document;
use parse::{Path, Shape};
pub(in crate::lint) use parse::{Word, regular, words};
use run::Run;

pub(super) struct Query(Vec<Path>);

pub(super) struct Match {
    pub kind: Kind,
    pub start: u32,
}

impl Query {
    pub(super) fn parse(text: &str) -> Option<Self> {
        let paths = parse::parse(text)?;
        (Shape::of(&paths) == Some(Shape::Nodes)).then_some(Self(paths))
    }

    pub(super) fn select(&self, source: &Source<'_, '_>) -> Result<Vec<Match>, SyntaxError> {
        let unsure = |start: u32| SyntaxError {
            offset: start,
            message: "The path query of the rules cannot be read here".to_owned(),
        };
        let document = source.document().ok_or_else(|| unsure(0))?;
        let run = Run::new(document, source);
        let found = run.select(&self.0, DOCUMENT).ok_or_else(|| unsure(0))?;
        let matches = found.into_iter().map(|at| {
            let item = document.item(at);
            let kind = item.kind.filter(|_| item.is_placed);
            let kind = kind.ok_or_else(|| unsure(item.start))?;
            Ok(Match {
                kind,
                start: item.start,
            })
        });
        matches.collect()
    }
}
