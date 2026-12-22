use rasp_ruby::ast::{Child, LocKey, Node};
use rasp_ruby::source::{Range, Source};
use std::fmt::Write as _;

fn escape(bytes: impl AsRef<[u8]>) -> String {
    let mut out = String::new();
    for &b in bytes.as_ref() {
        if (33..127).contains(&b) && b != 92 {
            out.push(b as char);
        } else {
            _ = write!(out, "\\x{b:02x}");
        }
    }
    out
}

fn decimal(text: &str) -> String {
    let lower = text.replace('_', "").to_lowercase();
    let lower = lower.trim_start_matches('+');
    let (sign, digits) = lower
        .strip_prefix('-')
        .map_or(("", lower), |rest| ("-", rest));
    let (radix, digits) = match digits.as_bytes() {
        [b'0', b'x', ..] => (16, &digits[2..]),
        [b'0', b'b', ..] => (2, &digits[2..]),
        [b'0', b'd', ..] => (10, &digits[2..]),
        [b'0', b'o', ..] => (8, &digits[2..]),
        [b'0', _, ..] => (8, &digits[1..]),
        _ => (10, digits),
    };
    let mut number = vec![0_u32];
    for digit in digits.chars().filter_map(|c| c.to_digit(radix)) {
        let mut carry = digit;
        for place in &mut number {
            *place = *place * radix + carry;
            carry = *place / 10;
            *place %= 10;
        }
        while carry > 0 {
            number.push(carry % 10);
            carry /= 10;
        }
    }
    let number: String = number.iter().rev().map(u32::to_string).collect();
    if number == "0" {
        return number;
    }
    format!("{sign}{number}")
}

fn span(r: Range<'_>) -> String {
    format!("{}-{}", r.begin_pos(), r.end_pos())
}

fn dump(node: Node<'_>, binary: bool, depth: usize, out: &mut String) {
    let locs: Vec<String> = LocKey::ALL
        .iter()
        .filter_map(|(key, name)| node.loc(*key).map(|r| format!("{name}:{}", span(r))))
        .collect();
    let children: Vec<String> = node
        .children()
        .map(|c| match c {
            Child::None => "nil".to_owned(),
            Child::Node(_) => "@".to_owned(),
            Child::Sym(s) => match binary.then(|| {
                s.chars()
                    .map(|c| u8::try_from(c).ok())
                    .collect::<Option<Vec<u8>>>()
            }) {
                Some(Some(bytes)) => format!(":{}", escape(bytes)),
                _ => format!(":{}", escape(s)),
            },
            Child::Str(_) if node.kind().name() == "rational" => "R".to_owned(),
            Child::Str(_) if node.kind().name() == "complex" => "C".to_owned(),
            Child::Str(s) => format!("\"{}", escape(s)),
            Child::Int(s) => format!("i{}", decimal(s)),
            Child::Float(_) => "f".to_owned(),
        })
        .collect();
    _ = writeln!(
        out,
        "{}{} {} {} [{}]",
        " ".repeat(depth),
        node.kind().name(),
        node.expr().map_or("-".to_owned(), span),
        locs.join(","),
        children.join(" ")
    );
    for child in node.child_nodes() {
        dump(child, binary, depth + 1, out);
    }
}

fn main() {
    let version = std::env::args().nth(1).unwrap().replace('.', "");
    let version = version.parse().unwrap();
    let list = std::fs::read_to_string(std::env::args().nth(2).unwrap()).unwrap();
    let mut stdout = std::io::BufWriter::new(std::io::stdout().lock());
    for path in list.lines() {
        let mut out = format!("=== {path}\n");
        let bytes = std::fs::read(path).unwrap();
        if let Ok(source) = Source::decode(path, bytes) {
            let parsed = rasp_ruby::parse::parse(&source, version);
            if let Some((at, message)) = &parsed.error {
                _ = writeln!(out, "INVALID {at} {message}");
            } else {
                if let Some(root) = parsed.tree.root() {
                    dump(root, source.binary().is_some(), 0, &mut out);
                }
                out.push_str("TOKENS\n");
                for t in &parsed.tokens {
                    _ = writeln!(out, "{} {}-{}", t.kind, t.begin, t.end);
                }
                out.push_str("COMMENTS\n");
                for c in &parsed.comments {
                    _ = writeln!(out, "{}-{}", c.0, c.1);
                }
            }
        } else {
            out.push_str("INVALID enc\n");
        }
        std::io::Write::write_all(&mut stdout, out.as_bytes()).unwrap();
    }
}
