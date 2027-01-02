use crate::found::Found;
use crate::script::Script;

pub(super) fn numbers(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["return", "exit"]) {
        let is_return = call.is(&["return"]);
        let (first, is_alone) = match call.args() {
            [first] => (first, true),
            [first, ..] => (first, false),
            [] => continue,
        };
        let span = script.span(first.id);
        if !is_alone {
            found.add(
                if is_return { 2151 } else { 2241 },
                span,
                format!("{} takes one number from 0 to 255", call.name),
            );
            continue;
        }
        let Some(text) = first.literal.as_deref() else {
            if !is_return && first.starts_with("-") {
                out_of_range(found, span);
            }
            continue;
        };
        let is_number = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        if !is_number && !text.is_empty() && !text.starts_with('-') {
            found.add(
                if is_return { 2152 } else { 2242 },
                span,
                format!(
                    "{} takes a number from 0 to 255, and other results belong on standard output",
                    call.name
                ),
            );
        } else if !is_return && (text.starts_with('-') || is_number && text.parse::<u8>().is_err())
        {
            out_of_range(found, span);
        }
    }
}

fn out_of_range(found: &mut Found, span: (usize, usize)) {
    found.add(
        2340,
        span,
        "an exit status goes from 0 to 255, and the shell turns this number into another one",
    );
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_status_is_a_small_number() {
        for (code, text, place) in [
            (2151, "f() { return 1 2; }", "1:14-1:15"),
            (2152, "f() { return a; }", "1:14-1:15"),
            (2241, "exit 1 2", "1:6-1:7"),
            (2242, "exit a", "1:6-1:7"),
            (2340, "exit -1", "1:6-1:8"),
            (2340, "exit 256", "1:6-1:9"),
        ] {
            assert_eq!(places(code, "bash", text), [place], "{text}");
        }
        for code in [2151, 2152, 2241, 2242, 2340] {
            let text = "exit 255; exit $a; f() { return -1; return $a; return; }";
            assert_eq!(places(code, "bash", text), [""; 0], "{code}");
        }
    }
}
