mod compound_hash;
mod eval;
mod io_methods;
mod json_load;
mod marshal_load;
mod open;
mod yaml_load;

use crate::cop::CopDef;

pub static COPS: &[&CopDef] = &[
    &compound_hash::COP,
    &eval::COP,
    &io_methods::COP,
    &json_load::COP,
    &marshal_load::COP,
    &open::COP,
    &yaml_load::COP,
];
