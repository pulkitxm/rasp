use crate::ast::{Ast, Scanned};
use crate::{Error, Options, Result};

pub(crate) fn parse(_scanned: Scanned, _options: &Options) -> Result<Ast> {
    Err(Error::unsupported(0, "the parser is not finished"))
}
