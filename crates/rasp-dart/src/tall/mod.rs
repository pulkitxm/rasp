use crate::ast::{Ast, NodeId};
use crate::options::{Options, Version};
use crate::{Error, Result};

pub(crate) fn format(
    _ast: &Ast,
    _node: NodeId,
    _options: &Options,
    _version: Version,
    _line_ending: &str,
    _statement: bool,
) -> Result<String> {
    Err(Error::unsupported(0, "the tall style is not finished"))
}
