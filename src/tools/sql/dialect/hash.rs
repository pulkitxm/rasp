use sqruff_lib_core::parser::segments::ErasedSegment;

fn operand(comment: &str) -> Option<&str> {
    let rest = comment
        .strip_prefix("#>>")
        .or_else(|| comment.strip_prefix("#>"));
    rest.or_else(|| {
        comment
            .strip_prefix("#-")
            .filter(|rest| !rest.starts_with('-'))
    })
}

pub(super) fn is_an_operator(comment: &str) -> bool {
    operand(comment).is_some_and(|operand| {
        let operand = operand.trim_start();
        let is_an_array = || {
            let word = operand.get(..5);
            let rest = operand.get(5..).unwrap_or_default().trim_start();
            word.is_some_and(|word| word.eq_ignore_ascii_case("array")) && rest.starts_with('[')
        };
        operand.starts_with(['\'', '$', '@', ':']) || is_an_array()
    })
}

pub(crate) fn hides_an_operator(tree: &ErasedSegment, is_postgres: bool) -> bool {
    let mut is_in_a_statement = false;
    tree.get_raw_segments().iter().any(|word| {
        let raw = word.raw();
        if word.is_code() && !raw.is_empty() {
            is_in_a_statement = raw != ";";
        }
        is_in_a_statement
            && word.is_comment()
            && raw.starts_with('#')
            && (is_postgres || operand(raw).is_some())
    })
}
