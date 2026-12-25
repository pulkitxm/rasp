mod add_runtime_dependency;
mod attribute_assignment;
mod dependency_version;
mod deprecated_attribute_assignment;
mod development_dependencies;
mod duplicated_assignment;
mod ordered_dependencies;
mod require_mfa;
mod required_ruby_version;
mod ruby_version_globals_usage;

use crate::cop::CopDef;

pub static COPS: &[&CopDef] = &[
    &add_runtime_dependency::COP,
    &attribute_assignment::COP,
    &dependency_version::COP,
    &deprecated_attribute_assignment::COP,
    &development_dependencies::COP,
    &duplicated_assignment::COP,
    &ordered_dependencies::COP,
    &require_mfa::COP,
    &required_ruby_version::COP,
    &ruby_version_globals_usage::COP,
];
