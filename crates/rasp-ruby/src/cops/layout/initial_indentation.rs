use crate::cop::{Cop, CopDef, Cx};
use crate::util::{Side, side_space_range};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(InitialIndentation),
    ..CopDef::new("Layout/InitialIndentation")
};

struct InitialIndentation;

impl<'a> Cop<'a> for InitialIndentation {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let Some(token) = cx.tokens.iter().find(|token| !token.is_comment()) else {
            return;
        };
        let token = token.range(cx.src);
        let space = side_space_range(token, Side::Left, false);
        if !space.is_empty() {
            let message = "Indentation of first line in file detected.";
            cx.add(token, message, |fix| fix.remove(space));
        }
    }
}
