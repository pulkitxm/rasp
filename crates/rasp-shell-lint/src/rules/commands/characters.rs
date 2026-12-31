use crate::found::Found;
use crate::script::Script;
use crate::words;

pub(super) fn ranges(script: &Script<'_>, found: &mut Found) {
    for call in script.utilities(&["tr"]) {
        for arg in call.args() {
            let Some(text) = arg.literal.as_deref() else {
                continue;
            };
            let is_quoted = !arg.word.is_some_and(words::is_glob);
            let span = script.span(arg.id);
            match text {
                "a-z" => found.add(
                    2018,
                    span,
                    "a-z leaves out letters with accents, [:lower:] has them",
                ),
                "A-Z" => found.add(
                    2019,
                    span,
                    "A-Z leaves out letters with accents, [:upper:] has them",
                ),
                _ => {
                    let inner = text
                        .strip_prefix('[')
                        .and_then(|text| text.strip_suffix(']'));
                    if is_quoted
                        && inner.is_some_and(|inner| {
                            inner.starts_with("[:")
                                || !inner.is_empty()
                                    && !inner.starts_with([':', '='])
                                    && !inner.contains('*')
                        })
                    {
                        found.add(
                            2021,
                            span,
                            "tr takes the square brackets around this range as characters of their own",
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn ranges_have_no_brackets_and_know_all_letters() {
        assert_eq!(places(2018, "sh", "tr A-Z a-z"), ["1:8-1:11"]);
        assert_eq!(places(2019, "sh", "tr A-Z a-z"), ["1:4-1:7"]);
        assert_eq!(
            places(2021, "sh", "tr -d '[a-z]' '[:lower:]'"),
            ["1:7-1:14"]
        );
    }
}
