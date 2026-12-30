use rasp_shell::ast::{SubstForm, WordPart};

use crate::found::{Edit, Found};
use crate::script::Script;

pub(super) fn old(script: &Script<'_>, found: &mut Found) {
    for (id, part) in script.parts() {
        if let WordPart::Cmd(subst) = part
            && subst.form == SubstForm::Backquotes
        {
            let (start, end) = script.span(id);
            let inside = script
                .text
                .get(start + 1..end.saturating_sub(1))
                .unwrap_or_default();
            if inside.is_empty() {
                continue;
            }
            let fix = if inside.contains(['\\', '#']) {
                Vec::new()
            } else {
                vec![
                    Edit::replace((start, start + 1), "$("),
                    Edit::replace((end - 1, end), ")"),
                ]
            };
            found.fixed(
                2006,
                (start, end),
                "write $(...) in place of backquotes",
                fix,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::{fixed, places};

    #[test]
    fn backquotes_become_parentheses() {
        assert_eq!(places(2006, "bash", "x=`a` y=$(b)"), ["1:3-1:6"]);
        assert_eq!(fixed(2006, "bash", "x=\"`a b`\""), "x=\"$(a b)\"");
    }
}
