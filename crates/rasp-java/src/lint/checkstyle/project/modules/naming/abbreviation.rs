use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::scope::{has_annotation, in_interface, is_field};
use crate::lint::checkstyle::tree::{Kind, Ref};

pub(super) fn build(_: &mut Options<'_>) -> Check {
    Box::new(|_, _| {})
}
