use crate::line::UnwrappedLine;
use crate::style::FormatStyle;
use crate::token::{Arenas, Tok};
pub struct UnwrappedLineParser<'a>(&'a Arenas<'a>);
impl<'a> UnwrappedLineParser<'a> {
    pub fn new(
        arenas: &'a Arenas<'a>,
        _style: &FormatStyle,
        _first: u32,
        _tokens: Vec<Tok<'a>>,
    ) -> Self {
        Self(arenas)
    }
    pub fn parse(self) -> Vec<Vec<UnwrappedLine<'a>>> {
        vec![]
    }
}
