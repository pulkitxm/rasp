mod annotations;
mod blocks;
mod coding;
mod comments;
mod design;
mod google;
mod headers;
mod imports;
mod javadoc;
mod modifiers;
mod naming;
mod regexp;
mod sizes;
mod whitespace;

use super::Build;
pub(super) use javadoc::{Comments, Reader};

pub(super) const GROUPS: &[&[(&str, Build)]] = &[
    annotations::CHECKS,
    blocks::CHECKS,
    coding::CHECKS,
    comments::CHECKS,
    design::CHECKS,
    google::CHECKS,
    headers::CHECKS,
    imports::CHECKS,
    javadoc::CHECKS,
    modifiers::CHECKS,
    naming::CHECKS,
    regexp::CHECKS,
    sizes::CHECKS,
    whitespace::CHECKS,
];
