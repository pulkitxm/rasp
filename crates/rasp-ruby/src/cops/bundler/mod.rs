mod duplicated_gem;
mod duplicated_group;
mod gem_comment;
mod gem_filename;
mod gem_version;
mod insecure_protocol_source;
mod ordered_gems;

use crate::cop::CopDef;

pub static COPS: &[&CopDef] = &[
    &duplicated_gem::COP,
    &duplicated_group::COP,
    &gem_comment::COP,
    &gem_filename::COP,
    &gem_version::COP,
    &insecure_protocol_source::COP,
    &ordered_gems::COP,
];
