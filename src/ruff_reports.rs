use serde_json::Value;

pub(crate) fn joins(format: &str) -> bool {
    matches!(format, "gitlab" | "rdjson" | "sarif" | "junit")
}

pub(crate) fn join(format: &str, documents: &[&str]) -> Option<String> {
    let documents: Vec<&str> = documents
        .iter()
        .copied()
        .filter(|text| !text.trim().is_empty())
        .collect();
    match format {
        "gitlab" => json(&documents, |first, next| append(first, next, "")),
        "rdjson" => json(&documents, |first, next| {
            append(first, next, "/diagnostics")
        }),
        "sarif" => json(&documents, |first, next| {
            append(first, next, "/runs/0/results")?;
            let rules = "/runs/0/tool/driver/rules";
            let known = first.pointer(rules)?.as_array()?;
            next.pointer_mut(rules)?
                .as_array_mut()?
                .retain(|rule| !known.contains(rule));
            append(first, next, rules)
        }),
        "junit" => junit(&documents),
        _ => None,
    }
}

fn json(documents: &[&str], add: impl Fn(&mut Value, &mut Value) -> Option<()>) -> Option<String> {
    let mut parsed = documents
        .iter()
        .map(|text| serde_json::from_str::<Value>(text).ok())
        .collect::<Option<Vec<Value>>>()?
        .into_iter();
    let mut joined = parsed.next()?;
    for mut next in parsed {
        add(&mut joined, &mut next)?;
    }
    serde_json::to_string_pretty(&joined).ok()
}

fn append(first: &mut Value, next: &mut Value, pointer: &str) -> Option<()> {
    let more = next.pointer_mut(pointer)?.as_array_mut()?;
    first.pointer_mut(pointer)?.as_array_mut()?.append(more);
    Some(())
}

const SUITES: &str = "</testsuites>";

fn junit(documents: &[&str]) -> Option<String> {
    let mut counts = [("tests", 0_u64), ("failures", 0), ("errors", 0)];
    let mut head = None;
    let mut body = String::new();
    for text in documents {
        let start = text.find("<testsuites")?;
        let open = start + text.get(start..)?.find('>')? + 1;
        let end = text.rfind(SUITES)?;
        let tag = text.get(start..open)?;
        for (name, count) in &mut counts {
            *count += attribute(tag, name)?.1.parse::<u64>().ok()?;
        }
        body.push_str(text.get(open..end)?.trim_end());
        _ = head.get_or_insert((text.get(..start)?, tag));
    }
    let (before, tag) = head?;
    let mut tag = tag.to_owned();
    for (name, count) in counts {
        let range = attribute(&tag, name)?.0;
        tag.replace_range(range, &count.to_string());
    }
    Some(format!("{before}{tag}{body}\n{SUITES}\n"))
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<(std::ops::Range<usize>, &'a str)> {
    let marker = format!(" {name}=\"");
    let start = tag.find(&marker)? + marker.len();
    let end = start + tag.get(start..)?.find('"')?;
    Some((start..end, tag.get(start..end)?))
}
