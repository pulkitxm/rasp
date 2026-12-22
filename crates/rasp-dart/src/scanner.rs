use crate::ast::Scanned;
use crate::options::Features;
use crate::{Error, Result};

pub(crate) fn scan(_source: &str, _features: &Features) -> Result<Scanned> {
    Err(Error::unsupported(0, "the scanner is not finished"))
}
