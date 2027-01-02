const KEPT: &[&str] = &[
    "align", "alt", "checked", "disabled", "href", "src", "start", "title",
];

pub(super) fn of(html: &str) -> String {
    let mut shape = String::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        let (before, tag_and_after) = rest.split_at(at);
        shape.extend(before.split_whitespace());
        rest = tag_and_after;
        let second = rest.chars().nth(1);
        let is_tag = second.is_some_and(|c| c == '/' || c.is_ascii_alphabetic());
        let end = if is_tag { end_of_tag(rest) } else { None };
        let (piece, after) = rest.split_at(end.unwrap_or(1));
        if end.is_some() {
            shape.push_str(&tag(piece));
        } else {
            shape.push_str(piece);
        }
        rest = after;
    }
    shape.extend(rest.split_whitespace());
    shape.replace("<h2>Footnotes</h2>", "")
}

fn end_of_tag(text: &str) -> Option<usize> {
    let mut quote = None;
    for (at, c) in text.char_indices() {
        match quote {
            Some(open) if c == open => quote = None,
            None if c == '>' => return Some(at + 1),
            None if c == '"' || c == '\'' => quote = Some(c),
            _ => {}
        }
    }
    None
}

fn tag(text: &str) -> String {
    let inside = text
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim_end_matches('/');
    let name = inside.split_whitespace().next().unwrap_or_default();
    let mut kept: Vec<String> = KEPT
        .iter()
        .filter(|_| !inside.contains("data-footnote"))
        .filter_map(|key| {
            let (_, after) = inside.split_once(&format!(" {key}=\""))?;
            let (value, _) = after.split_once('"')?;
            Some(format!(" {key}={value}"))
        })
        .collect();
    kept.sort();
    format!("<{name}{}>", kept.concat())
}
