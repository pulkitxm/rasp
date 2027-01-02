use rasp_shell::Slip;

use crate::Source;
use crate::dialect::Dialect;
use crate::found::Found;

pub(super) fn syntax(source: &Source<'_>, found: &mut Found) {
    if source.is_unsupported() {
        return;
    }
    for (slip, span) in source.slips {
        if *slip == Slip::Decimals
            && (source.dialect == Dialect::Ksh || is_key(source.text, span.0))
        {
            continue;
        }
        let (code, message) = meaning(*slip);
        found.add(code, *span, message);
    }
    let Some(stop) = source.stop else {
        return;
    };
    found.add(1072, (stop.at, stop.at), stop.text.as_str());
    if let Some((at, keyword)) = glued_test(source.text, stop.at) {
        found.add(
            1069,
            (at, at),
            format!("a space is missing between {keyword} and ["),
        );
    }
    let mut open = stop.open.iter().rev();
    if let Some(at) = open.next() {
        found.add(
            1073,
            (*at, *at),
            "this cannot be read to its end, so the script was not checked further",
        );
    }
    if let Some(at) = open.next() {
        found.add(
            1009,
            (*at, *at),
            "the part that cannot be read is inside this",
        );
    }
}

fn glued_test(text: &str, stop: usize) -> Option<(usize, &'static str)> {
    let before = text.get(..stop)?;
    let start = before.rfind('\n').map_or(0, |at| at + 1);
    let line = before.get(start..)?;
    ["elif", "if", "while", "until"]
        .into_iter()
        .filter_map(|keyword| {
            let at = line.rfind(keyword)?;
            let (ahead, behind) = (line.get(..at)?, line.get(at + keyword.len()..)?);
            let is_word = ahead.trim_end_matches([' ', '\t']).len() < ahead.len()
                || ahead.is_empty()
                || ahead.ends_with([';', '(', '&', '|']);
            let is_glued =
                behind.starts_with('[') || behind.is_empty() && text.get(stop..)?.starts_with('[');
            (is_word && is_glued).then_some((start + at + keyword.len(), keyword))
        })
        .max()
}

fn is_key(text: &str, at: usize) -> bool {
    let before = text.get(..at).unwrap_or_default();
    let Some((before, _)) = before
        .rsplit_once('[')
        .filter(|(_, inside)| !inside.contains([']', '\n']))
    else {
        return false;
    };
    let name = before
        .rsplit(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_')
        .next()
        .unwrap_or_default();
    !name.is_empty() && text.lines().any(|line| declares_table(line, name))
}

fn declares_table(line: &str, name: &str) -> bool {
    let mut words = line
        .split(|letter: char| letter.is_whitespace() || letter == ';')
        .skip_while(|word| !matches!(*word, "declare" | "typeset" | "local"));
    words.any(|word| word.starts_with('-') && word.contains('A'))
        && words.any(|word| word.split('=').next() == Some(name))
}

const fn meaning(slip: Slip) -> (u16, &'static str) {
    match slip {
        Slip::GluedBrace => (1054, "a group needs a space or a new line behind {"),
        Slip::Glued => (1035, "a space is missing here"),
        Slip::Parameters => (
            1065,
            "a function names no parameters, read them as $1 and $2",
        ),
        Slip::CallParen => (1036, "( has no meaning here, quote it if it is text"),
        Slip::NoBody => (1064, "a function needs a body in { }"),
        Slip::EmptyGroup => (1055, "a group needs a command, : does nothing"),
        Slip::OpenGroup => (1056, "a } is missing here, or it does not start a command"),
        Slip::NestedCommand => (1102, "write $( ( with a space, this is no arithmetic"),
        Slip::NestedGroup => (1105, "write ( ( with a space, this is no arithmetic"),
        Slip::Decimals => (
            2079,
            "the shell counts in whole numbers only, use bc or awk",
        ),
        Slip::IndentedEnd => (1039, super::heredocs::INDENTED_END),
        Slip::NoDo => (1058, "a loop needs do in front of its commands"),
        Slip::GluedBracket => (1020, "a space is missing in front of ]"),
        Slip::ExtraParen => (1088, "the script is read up to this ( only"),
        Slip::ExtraClose => (
            1089,
            "nothing is open that this could end, the script is read up to here only",
        ),
        Slip::ExtraWord => (1141, "a ; or a new line is missing in front of this"),
        Slip::AfterTest => (1140, "&& or || is missing between this and the test"),
        Slip::IfWithoutThen => (1049, "then is missing behind the condition of this if"),
        Slip::NoThen => (1050, "then is missing here or further up"),
        Slip::IfWithoutFi => (1046, "this if has no fi"),
        Slip::NoFi => (1047, "fi is missing here or further up"),
        Slip::DoWithoutDone => (1061, "this do has no done"),
        Slip::NoDone => (1062, "done is missing here or further up"),
        Slip::Extra => (
            1070,
            "no command can start here, the script is read up to here only",
        ),
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    fn all(text: &str, codes: &[u16]) -> Vec<Vec<String>> {
        codes
            .iter()
            .map(|code| places(*code, "bash", text))
            .collect()
    }

    #[test]
    fn a_keyword_needs_a_space() {
        for (text, at) in [
            ("if[ a ]; then b; fi", "1:3-1:3"),
            ("a\n  while[[ a ]]; do b; done", "2:8-2:8"),
            ("if a; then b; elif[ c ]; then d; fi", "1:19-1:19"),
        ] {
            assert_eq!(places(1069, "bash", text), [at], "{text}");
        }
        assert_eq!(places(1069, "bash", "gif[ a ]"), [""; 0]);
    }

    #[test]
    fn a_script_that_cannot_be_read_is_reported() {
        for (text, end, inner, outer) in [
            ("if a; then", "1:11-1:11", "1:7-1:7", vec!["1:1-1:1"]),
            ("a \"b\nc", "2:2-2:2", "1:3-1:3", vec!["1:1-1:1"]),
            ("f() { a", "1:8-1:8", "1:5-1:5", vec!["1:1-1:1"]),
            ("if a; b; fi", "1:12-1:12", "1:1-1:1", vec![]),
            ("(a", "1:3-1:3", "1:1-1:1", vec![]),
            (
                "for ((a;b;c)); d; done",
                "1:16-1:16",
                "1:5-1:5",
                vec!["1:1-1:1"],
            ),
            ("if a; then fi", "1:14-1:14", "1:7-1:7", vec!["1:1-1:1"]),
            (
                "if a; then b; else fi",
                "1:22-1:22",
                "1:15-1:15",
                vec!["1:1-1:1"],
            ),
            ("for a in b; do\ndone", "2:5-2:5", "1:1-1:1", vec![]),
            (
                "if a; then b; elif c; then fi",
                "1:30-1:30",
                "1:15-1:15",
                vec!["1:1-1:1"],
            ),
            ("( )", "1:4-1:4", "1:1-1:1", vec![]),
            ("a <<'X'\nb\n X", "3:3-3:3", "1:3-1:3", vec!["1:1-1:1"]),
            ("local a=(b; c)", "1:11-1:11", "1:9-1:9", vec!["1:7-1:7"]),
            ("while; do b; done", "1:6-1:6", "1:1-1:1", vec![]),
            ("a() { }", "1:8-1:8", "1:5-1:5", vec!["1:1-1:1"]),
            ("x=(a & b)", "1:6-1:6", "1:3-1:3", vec!["1:1-1:1"]),
            ("[[ a = ]]", "1:9-1:9", "1:1-1:1", vec![]),
            ("[ -f ]", "1:7-1:7", "1:1-1:1", vec![]),
            (
                "case a in b) c; d) e;; esac",
                "1:18-1:18",
                "1:11-1:11",
                vec!["1:1-1:1"],
            ),
            ("while a; b; done", "1:17-1:17", "1:1-1:1", vec![]),
            ("function a b { c; }", "1:12-1:12", "1:1-1:1", vec![]),
            ("a <<X\nb", "2:2-2:2", "1:3-1:3", vec!["1:1-1:1"]),
            ("[[ $a = b]]; c", "1:12-1:12", "1:1-1:1", vec![]),
            ("() { a; }", "1:4-1:4", "1:1-1:1", vec![]),
            ("a <b> <c>", "1:8-1:8", "1:5-1:5", vec!["1:1-1:1"]),
            ("a 3>#b\nc", "1:7-1:7", "1:4-1:4", vec!["1:1-1:1"]),
        ] {
            assert_eq!(places(1072, "bash", text), [end], "{text}");
            assert_eq!(places(1073, "bash", text), [inner], "{text}");
            assert_eq!(places(1009, "bash", text), outer, "{text}");
        }
        let wrong = "a\n# shellcheck why: b\nc";
        assert_eq!(places(1072, "bash", wrong), ["2:17-2:17"]);
        assert_eq!(places(1073, "bash", wrong), ["2:1-2:1"]);
        assert_eq!(
            places(1072, "bash", "# shellcheck disable=SC1072\nif true; then"),
            [""; 0]
        );
    }

    #[test]
    fn a_brace_without_a_space_opens_a_group() {
        assert_eq!(
            all("{% a %}\nb", &[1054, 1056, 1072, 1073]),
            [["1:2-1:2"], ["2:2-2:2"], ["2:2-2:2"], ["1:1-1:1"]]
        );
        assert_eq!(places(1054, "bash", "{{ a\n}}"), ["1:2-1:2"]);
        assert_eq!(places(1072, "bash", "{{ a\n}}"), [""; 0]);
        assert_eq!(places(1054, "bash", "{# a\nb; }"), [""; 0]);
        assert_eq!(places(1055, "bash", "{}"), ["1:2-1:2"]);
        assert_eq!(places(1072, "bash", "{}"), ["1:3-1:3"]);
    }

    #[test]
    fn parentheses_out_of_place_are_reported() {
        assert_eq!(places(1065, "bash", "f(a) { b; }"), ["1:3-1:3"]);
        assert_eq!(places(1064, "bash", "f() a"), ["1:5-1:5"]);
        assert_eq!(all("a b(c)", &[1036, 1088]), [["1:4-1:4"], ["1:4-1:4"]]);
        assert_eq!(
            all("a%b() { c; }", &[1036, 1088]),
            [["1:4-1:4"], ["1:4-1:4"]]
        );
        assert_eq!(
            all("[[ a == {1}(b) ]]", &[1036, 1072]),
            [["1:12-1:12"], ["1:12-1:12"]]
        );
        assert_eq!(places(1072, "bash", "a b(c)"), [""; 0]);
        assert_eq!(places(1089, "bash", "a\nfi"), ["2:1-2:1"]);
        assert_eq!(places(1070, "bash", "{ a; } b"), ["1:8-1:8"]);
        assert_eq!(places(1141, "bash", "{ a; } b\"c\" d"), ["1:8-1:12"]);
        assert_eq!(places(1141, "bash", "{ a; }\"b\""), ["1:7-1:10"]);
        assert_eq!(places(1073, "bash", "{ a; }$b"), [""; 0]);
        assert_eq!(places(1073, "bash", "{ a; }\""), ["1:7-1:7"]);
        assert_eq!(places(1070, "bash", "{ a; }\""), [""; 0]);
        assert_eq!(places(1073, "bash", "a \"${ b }\"").len(), 1);
        assert_eq!(
            all("[[ $a ]] b", &[1070, 1140, 1141]).concat(),
            ["1:10-1:10"; 2]
        );
        assert_eq!(
            all("{ a\nb(c={d}, e)\n}", &[1036, 1056, 1065, 1072]),
            [["2:2-2:2"], ["2:2-2:2"], ["2:3-2:3"], ["2:2-2:2"]]
        );
        assert_eq!(
            all("for a ($b); do c; done", &[1058, 1072]),
            [["1:7-1:7"], ["1:7-1:7"]]
        );
    }

    #[test]
    fn a_negation_without_a_space_is_read() {
        assert_eq!(
            places(1035, "bash", "if !$a || !(b; c); then d; fi"),
            ["1:5-1:5", "1:12-1:12"]
        );
        assert_eq!(places(2007, "bash", "! a; !(b $[c])"), ["1:10-1:14"]);
        assert_eq!(places(1035, "bash", "! a; [ ! $b ]; a !b"), [""; 0]);
    }

    #[test]
    fn a_test_operator_without_a_space_is_read() {
        for (text, place) in [
            ("[[ !$a ]]", "1:5-1:5"),
            ("[[ !-f a ]]", "1:5-1:5"),
            ("[[ $a =b ]]", "1:8-1:8"),
            ("[[ $a =~\"b\" ]]", "1:9-1:9"),
            ("[[ $a -eq1 ]]", "1:10-1:10"),
            ("[ !$a ]", "1:4-1:4"),
            ("[ !-f a ]", "1:4-1:4"),
            ("[ $a =b ]", "1:7-1:7"),
            ("[ $a>1 ]", "1:6-1:6"),
            ("[ -z\"$a\" ]", "1:5-1:5"),
            ("[ $a -eq\"1\" ]", "1:9-1:9"),
            ("[ ! \\(a = b \\) ]", "1:7-1:7"),
            ("[$a = b ]", "1:1-1:2"),
            ("[[$a = b ]]", "1:1-1:3"),
        ] {
            assert_eq!(places(1035, "bash", text), [place], "{text}");
            assert_eq!(places(1072, "bash", text), [""; 0], "{text}");
        }
        for text in [
            "[ a=b ]",
            "[ $a != b ]",
            "[[ a==b ]]",
            "[a-z] b",
            "[[ $a -eq 1 && ! -f b ]]",
        ] {
            assert_eq!(places(1035, "bash", text), [""; 0], "{text}");
        }
    }

    #[test]
    fn commands_that_look_like_arithmetic_are_read() {
        assert_eq!(places(1102, "bash", "b $((a; c) | d)"), ["1:3-1:3"]);
        assert_eq!(places(1105, "bash", "((a; c) | d)"), ["1:1-1:1"]);
        assert_eq!(places(1072, "bash", "b $((a; c) | d)"), [""; 0]);
    }

    #[test]
    fn forms_of_other_shells_do_not_end_the_reading() {
        for text in [
            "a ${(f)b}",
            "a \"${b[$c:$d]:-}\"",
            "a=([x.y]=1 [:b]=2)",
            "a ${.sh.version}",
            "a ${@b@}",
            "a | ! b",
            "[[ $a =~ (^${b} ) ]] && [[ $a =~ ('b' c|$d e)$ && -n $f ]]",
            "x[1]=(a b)",
        ] {
            assert_eq!(places(1072, "bash", text), [""; 0], "{text}");
            assert_eq!(
                places(1007, "bash", &format!("{text}\nc= d")).len(),
                1,
                "{text}"
            );
        }
        assert_eq!(places(2079, "bash", "a $((b * 1.5))"), ["1:10-1:13"]);
        assert_eq!(places(2079, "ksh", "a $((b * 1.5))"), [""; 0]);
        assert_eq!(
            places(2079, "bash", "a[1.5]=b; a=([1.5]=c)"),
            ["1:3-1:6", "1:15-1:18"]
        );
        assert_eq!(places(2079, "bash", "x=([1.5]=a)"), ["1:5-1:8"]);
        for text in [
            "declare -A a; a[1.5]=b",
            "declare -A a; a[b.8.c]=b",
            "f() { local -gA b a=(); }\na[1.5]=b",
        ] {
            assert_eq!(places(2079, "bash", text), [""; 0], "{text}");
        }
        assert_eq!(
            places(2079, "bash", "declare -A b; a[1.5]=b"),
            ["1:17-1:20"]
        );
        assert_eq!(places(1072, "bash", "a[1]= b"), [""; 0]);
        assert_eq!(places(1089, "bash", "a )"), ["1:3-1:3"]);
        assert_eq!(
            places(2079, "bash", "declare -A a=([1.5]=b); b ${a[1.5]}"),
            [""; 0]
        );
    }
}
