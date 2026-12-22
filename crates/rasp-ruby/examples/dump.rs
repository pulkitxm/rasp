use rasp_ruby::ast::{Child, LocKey, Node};
use rasp_ruby::source::{Range, Source};
use std::fmt::Write as _;

fn escape(bytes: &[u8]) -> String {
    let mut out = String::new();
    for &b in bytes {
        if (33..127).contains(&b) && b != 92 {
            out.push(b as char);
        } else {
            _ = write!(out, "\\x{b:02x}");
        }
    }
    out
}

fn span(r: Range<'_>) -> String {
    format!("{}-{}", r.begin_pos(), r.end_pos())
}

fn dump(node: Node<'_>, depth: usize, out: &mut String) {
    let locs: Vec<String> = LocKey::ALL
        .iter()
        .filter_map(|(key, name)| node.loc(*key).map(|r| format!("{name}:{}", span(r))))
        .collect();
    let children: Vec<String> = node
        .children()
        .map(|c| match c {
            Child::None => "nil".to_owned(),
            Child::Node(_) => "@".to_owned(),
            Child::Sym(s) => format!(":{}", escape(s.as_bytes())),
            Child::Str(_) if node.kind().name() == "rational" => "R".to_owned(),
            Child::Str(_) if node.kind().name() == "complex" => "C".to_owned(),
            Child::Str(s) => format!("\"{}", escape(s)),
            Child::Int(s) => format!("i{}", c.int().map_or(s.to_owned(), |i| i.to_string())),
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
        dump(child, depth + 1, out);
    }
}

fn main() {
    let list = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let mut stdout = std::io::BufWriter::new(std::io::stdout().lock());
    for path in list.lines() {
        let mut out = format!("=== {path}\n");
        let bytes = std::fs::read(path).unwrap();
        if let Ok(text) = String::from_utf8(bytes) {
            let source = Source::new(path, text);
            let parsed = rasp_ruby::parse::parse(&source);
            if let Some((at, _)) = &parsed.error {
                _ = writeln!(out, "INVALID {at}");
            } else {
                if let Some(root) = parsed.tree.root() {
                    dump(root, 0, &mut out);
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
