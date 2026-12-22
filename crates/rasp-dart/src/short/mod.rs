use crate::ast::{Ast, NodeId};
use crate::{Error, Options, Result};

pub(crate) fn format(
    _ast: &Ast,
    _node: NodeId,
    _options: &Options,
    _line_ending: &str,
    _statement: bool,
) -> Result<String> {
    Err(Error::unsupported(0, "the short style is not finished"))
}
