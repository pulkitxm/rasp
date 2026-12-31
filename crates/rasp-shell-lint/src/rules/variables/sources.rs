use crate::found::Found;
use crate::script::Script;
use crate::sources::{Target, Unread, is_source};

pub(super) fn unread(script: &Script<'_>, found: &mut Found) {
    for call in script.own_calls().filter(|call| is_source(call)) {
        let (Some(target), Some(arg)) = (script.target(call), call.args().first()) else {
            continue;
        };
        let span = script.span(arg.id);
        match target {
            Target::NotConstant => found.add(
                1090,
                span,
                "the name of this script is only known when it runs, so it was not read; # shellcheck source=FILE names it",
            ),
            Target::Unread { path, reason } => {
                let reason = match reason {
                    Unread::NotGiven => "it is not among the checked files",
                    Unread::Missing(reason) => reason,
                };
                found.add(1091, span, format!("{path} was not read: {reason}"));
            }
            Target::Loops(path) => {
                found.add(1091, span, format!("{path} was not read again, because it is being read"));
            }
            Target::Broken { path, reason } => found.add(
                1094,
                span,
                format!("{path} is not valid shell code, so nothing in it was read: {reason}"),
            ),
            Target::Followed(_) | Target::Empty => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::{Folder, places, places_with};

    #[test]
    fn a_script_with_a_syntax_error_is_named() {
        let files = Folder(&[("a", "if b; then")]);
        assert_eq!(places_with(1094, "bash", ". ./a", &files), ["1:3-1:6"]);
    }

    #[test]
    fn a_script_that_cannot_be_read_is_named() {
        assert_eq!(
            places(1090, "bash", ". \"$x\"\n. $x/a/$y\n. ~/a"),
            ["1:3-1:7", "2:3-2:10", "3:3-3:6"]
        );
        assert_eq!(
            places(1091, "bash", ". ./a.sh\nsource -- a\n. /dev/null"),
            ["1:3-1:9", "2:8-2:10"]
        );
        assert_eq!(
            places(1091, "bash", "# shellcheck source=a.sh\n. \"$x\""),
            ["2:3-2:7"]
        );
        assert_eq!(places(1091, "bash", ". \"$x/a.sh\""), ["1:3-1:12"]);
    }
}
