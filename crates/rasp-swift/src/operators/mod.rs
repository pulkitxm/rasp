mod folding;
mod table;

pub use folding::fold_all;
pub use table::{Associativity, PrecedenceGroup, infix_precedence_group};
