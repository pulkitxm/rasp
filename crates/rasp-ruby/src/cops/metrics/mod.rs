mod abc_size;
mod block_length;
mod block_nesting;
mod class_length;
mod collection_literal_length;
mod cyclomatic_complexity;
mod method_length;
mod module_length;
mod parameter_lists;
mod perceived_complexity;

use crate::cop::CopDef;

pub static COPS: &[&CopDef] = &[
    &cyclomatic_complexity::COP,
    &abc_size::COP,
    &block_length::COP,
    &block_nesting::COP,
    &class_length::COP,
    &collection_literal_length::COP,
    &method_length::COP,
    &module_length::COP,
    &parameter_lists::COP,
    &perceived_complexity::COP,
];
