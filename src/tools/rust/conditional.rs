use rustfix::Suggestion;

fn is_part_of_a_name(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn names(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text.get(..at).and_then(|before| before.chars().next_back());
        let after = text
            .get(at + name.len()..)
            .and_then(|after| after.chars().next());
        ![before, after].into_iter().flatten().any(is_part_of_a_name)
    })
}

fn end_of(text: &str, is_end: impl Fn(char, isize) -> bool) -> usize {
    let mut depth = 0_isize;
    for (at, letter) in text.char_indices() {
        match letter {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        if depth < 0 || is_end(letter, depth) {
            return at + letter.len_utf8();
        }
    }
    text.len()
}

fn conditional(text: &str) -> impl Iterator<Item = &str> {
    let start = |(at, _)| {
        let rest = text.get(at..)?;
        let attribute = rest.get(..end_of(rest, |letter, depth| letter == ']' && depth == 0))?;
        let condition: String = attribute.split_whitespace().collect();
        if condition.starts_with("#[cfg_attr(") {
            return Some(attribute);
        }
        let is_checked = ["#[cfg(test)]", "#[cfg(not(test))]"].contains(&&*condition);
        if is_checked || !condition.starts_with("#[cfg(") {
            return None;
        }
        let below = rest.get(attribute.len()..)?;
        let end = end_of(below, |letter, depth| {
            depth == 0 && matches!(letter, ';' | '}')
        });
        below.get(..end)
    };
    text.match_indices("#[").filter_map(start)
}

fn imported(message: &str) -> impl Iterator<Item = &str> {
    message.split('`').skip(1).step_by(2).filter_map(|path| {
        let mut parts = path.rsplit([':', ' ']).filter(|part| !part.is_empty());
        parts.find(|part| *part != "self")
    })
}

pub(super) fn may_need(text: &str, code: &str, message: &str, fix: &Suggestion) -> bool {
    match code {
        "unused_imports" => imported(message)
            .any(|name| conditional(text).any(|item| name == "*" || names(item, name))),
        "unused_mut" => fix
            .solutions
            .iter()
            .flat_map(|solution| &solution.replacements)
            .any(|replacement| {
                let start = replacement.snippet.range.end;
                let rest = text.get(start..).unwrap_or_default().trim_start();
                let name = rest.split(|letter| !is_part_of_a_name(letter)).next();
                let block = rest.get(..end_of(rest, |_, _| false)).unwrap_or(rest);
                let name = name.filter(|name| !name.is_empty());
                name.is_some_and(|name| conditional(block).any(|item| names(item, name)))
            }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{conditional, imported, names};

    #[test]
    fn only_items_below_a_condition_are_conditional() {
        let text = "use a::B;\n#[cfg(test)]\nmod t { B }\n#[cfg(windows)]\n#[inline]\nfn a(x: [u8; 3]) -> B { x }\nfn b() { C }\n#[cfg_attr(\n    x,\n    derive(D)\n)]\nstruct E;\n#[cfg( any(unix, x) )]\nuse f::F;\nfn g() {\n    #[cfg(x)]\n    h();\n    i()\n}\n";
        let found: Vec<&str> = conditional(text).map(str::trim).collect();
        assert_eq!(
            found,
            [
                "#[inline]\nfn a(x: [u8; 3]) -> B { x }",
                "#[cfg_attr(\n    x,\n    derive(D)\n)]",
                "use f::F;",
                "h();",
            ]
        );
    }

    #[test]
    fn a_name_is_a_whole_word() {
        assert!(names("x: Map<u8>", "Map"));
        assert!(!names("x: HashMap<u8>, Maps", "Map"));
    }

    #[test]
    fn the_names_of_imports_are_read_from_the_message() {
        let found: Vec<&str> = imported(
            "unused imports: `HashMap`, `a::B as C`, `std::fmt::self`, `crate::x::*` and `d`",
        )
        .collect();
        assert_eq!(found, ["HashMap", "C", "fmt", "*", "d"]);
    }
}
