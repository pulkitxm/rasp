use anyhow::{Context as _, Result, bail};
use serde_json::Value;

pub(super) struct Marked {
    pub(super) text: String,
    mark: String,
    count: usize,
}

pub(super) fn may_start_with_a_dash(text: &str) -> bool {
    text.split("<<").skip(1).any(|rest| {
        let word = rest.trim_start_matches([' ', '\t']);
        word.len() < rest.len() && word.starts_with('-')
    })
}

pub(super) fn mark(text: &str, tree: &str) -> Result<Option<Marked>> {
    let mut places = Vec::new();
    find(&serde_json::from_str(tree)?, text, &mut places);
    if places.is_empty() {
        return Ok(None);
    }
    places.sort_unstable();
    places.dedup();
    let mark = (1..=text.len())
        .map(|count| "\"\"".repeat(count) + "-")
        .find(|mark| !text.contains(mark))
        .context("no mark is free")?;
    let mut marked = text.to_owned();
    for place in places.iter().rev() {
        marked.replace_range(*place..=*place, &mark);
    }
    Ok(Some(Marked {
        text: marked,
        mark,
        count: places.len(),
    }))
}

fn find(node: &Value, text: &str, places: &mut Vec<usize>) {
    let offset = |place: &Value| usize::try_from(place.get("Offset")?.as_u64()?).ok();
    match node {
        Value::Array(nodes) => {
            for node in nodes {
                find(node, text, places);
            }
        }
        Value::Object(fields) => {
            let operator = fields.get("OpPos").and_then(offset);
            let word = fields.get("Word").and_then(|word| offset(word.get("Pos")?));
            if let Some((operator, word)) = operator.zip(word)
                && text.get(operator..word).is_some_and(is_plain_operator)
                && text.get(word..).is_some_and(|word| word.starts_with('-'))
            {
                places.push(word);
            }
            for node in fields.values() {
                find(node, text, places);
            }
        }
        _ => {}
    }
}

fn is_plain_operator(between: &str) -> bool {
    between
        .strip_prefix("<<")
        .is_some_and(|rest| !rest.starts_with(['<', '-']))
}

impl Marked {
    pub(super) fn unmark(&self, formatted: &str) -> Result<String> {
        let mut parts = formatted.split(&self.mark);
        let mut text = parts.next().unwrap_or_default().to_owned();
        let mut count = 0;
        for part in parts {
            text.truncate(text.trim_end_matches([' ', '\t']).len());
            if !text.ends_with("<<") {
                bail!("shfmt changed the end word of a here-document");
            }
            text.push_str(" -");
            text.push_str(part);
            count += 1;
        }
        if count != self.count && !formatted.is_empty() {
            bail!("shfmt changed the number of here-documents");
        }
        Ok(text)
    }
}
