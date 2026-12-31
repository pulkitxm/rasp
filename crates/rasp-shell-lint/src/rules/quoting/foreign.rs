use crate::Source;
use crate::found::Found;
use crate::tree::offset;

pub(super) fn expansion(source: &Source<'_>, found: &mut Found) {
    let Some(error) = source.error.filter(|_| !source.is_unsupported()) else {
        return;
    };
    let near = offset(error.pos()) + 2;
    let Some(open) = source.text.get(..near).and_then(|text| text.rfind("${")) else {
        return;
    };
    let start = open + 2;
    let Some(rest) = source.text.get(start..) else {
        return;
    };
    let is_nested = source
        .text
        .get(..open)
        .is_some_and(|text| text.ends_with("${"));
    if !is_nested && rest.starts_with(['(', '^', '.', '~', '{']) {
        found.add(
            2296,
            (start, start + length(rest)),
            "bash and sh have no expansion that starts like this: ${ needs a variable name after it",
        );
    }
}

fn length(rest: &str) -> usize {
    let mut depth = 0_usize;
    for (at, letter) in rest.char_indices() {
        match letter {
            '{' => depth += 1,
            '}' if depth == 0 => return at,
            '}' => depth -= 1,
            '\n' | '$' => return at,
            _ => {}
        }
    }
    rest.len()
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn flags_of_another_shell() {
        assert_eq!(places(2296, "bash", "a=(${(f)b})"), ["1:6-1:10"]);
        assert_eq!(places(2296, "bash", "a ${b}; if c"), [""; 0]);
    }
}
