use serde_json::Value;

pub(super) fn merged(texts: &[&str]) -> Option<String> {
    json(texts).or_else(|| junit(texts))
}

fn json(texts: &[&str]) -> Option<String> {
    let documents = texts
        .iter()
        .filter(|text| !text.trim().is_empty())
        .map(|text| serde_json::from_str::<Value>(text).ok())
        .collect::<Option<Vec<_>>>()?;
    let alike = [
        Value::is_array,
        |document: &Value| document.get("runs").is_some_and(Value::is_array),
        |document: &Value| document.get("diagnostics").is_some_and(Value::is_array),
    ]
    .iter()
    .any(|has_list| documents.iter().all(has_list));
    if !alike {
        return None;
    }
    let mut documents = documents.into_iter();
    let mut whole = documents.next()?;
    for document in documents {
        append(&mut whole, document);
    }
    let mut text = serde_json::to_string_pretty(&whole).ok()?;
    text.push('\n');
    Some(text)
}

fn append(whole: &mut Value, part: Value) {
    match (whole, part) {
        (Value::Array(whole), Value::Array(part)) => {
            for item in part {
                if !item.get("id").is_some_and(Value::is_string) || !whole.contains(&item) {
                    whole.push(item);
                }
            }
        }
        (Value::Object(whole), Value::Object(part)) => {
            if let (Some(Value::Array(runs)), Some(Value::Array(more))) =
                (whole.get_mut("runs"), part.get("runs"))
                && let (Some(run), Some(more)) = (runs.first_mut(), more.first())
            {
                append_run(run, more);
                return;
            }
            if let (Some(whole), Some(Value::Array(part))) =
                (whole.get_mut("diagnostics"), part.get("diagnostics"))
            {
                append(whole, Value::Array(part.clone()));
            }
        }
        _ => {}
    }
}

fn append_run(run: &mut Value, more: &Value) {
    for list in ["/results", "/tool/driver/rules"] {
        if let (Some(whole), Some(part)) = (run.pointer_mut(list), more.pointer(list)) {
            append(whole, part.clone());
        }
    }
}

fn junit(texts: &[&str]) -> Option<String> {
    let mut opening = None;
    let mut totals = [0_usize; 3];
    let mut suites = String::new();
    for text in texts.iter().filter(|text| !text.trim().is_empty()) {
        let start = text.find("<testsuites")?;
        let (head, rest) = text.get(start..)?.split_once('>')?;
        for (total, name) in totals.iter_mut().zip(COUNTS) {
            *total += count(head, name)?;
        }
        if !head.ends_with('/') {
            suites.push_str(rest.rsplit_once("</testsuites>")?.0);
        }
        opening = opening.or_else(|| Some((text.get(..start)?, head.trim_end_matches('/'))));
    }
    let (declaration, head) = opening?;
    let mut head = head.trim_end().to_owned();
    for (total, name) in totals.iter().zip(COUNTS) {
        let before = format!(" {name}=\"{}\"", count(&head, name)?);
        head = head.replacen(&before, &format!(" {name}=\"{total}\""), 1);
    }
    Some(format!("{declaration}{head}>{suites}</testsuites>\n"))
}

const COUNTS: [&str; 3] = ["tests", "failures", "errors"];

fn count(head: &str, name: &str) -> Option<usize> {
    let (_, rest) = head.split_once(&format!(" {name}=\""))?;
    rest.split_once('"')?.0.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::merged;

    #[test]
    fn reports_of_one_kind_become_one_document() {
        let junit = |name: &str, failures: usize| {
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"ruff\" tests=\"1\" failures=\"{failures}\" errors=\"0\">\n    <testsuite name=\"{name}\"/>\n</testsuites>\n"
            )
        };
        let both = merged(&[&junit("a.py", 1), &junit("b.py", 1)]).unwrap();
        assert_eq!(
            both,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"ruff\" tests=\"2\" failures=\"2\" errors=\"0\">\n    <testsuite name=\"a.py\"/>\n\n    <testsuite name=\"b.py\"/>\n</testsuites>\n"
        );
        let both = merged(&[
            r#"{"diagnostics":[{"code":1}],"severity":"warning"}"#,
            r#"{"diagnostics":[{"code":1},{"code":2}],"severity":"warning"}"#,
        ])
        .unwrap();
        let both: serde_json::Value = serde_json::from_str(&both).unwrap();
        assert_eq!(both["diagnostics"].as_array().unwrap().len(), 3);
        let sarif = |id: &str| {
            format!(
                r#"{{"runs":[{{"results":[{{"ruleId":"{id}"}}],"tool":{{"driver":{{"rules":[{{"id":"X"}},{{"id":"{id}"}}]}}}}}}]}}"#
            )
        };
        let both = merged(&[&sarif("A"), &sarif("B")]).unwrap();
        let both: serde_json::Value = serde_json::from_str(&both).unwrap();
        assert_eq!(both["runs"].as_array().unwrap().len(), 1);
        assert_eq!(both["runs"][0]["results"].as_array().unwrap().len(), 2);
        assert_eq!(
            both["runs"][0]["tool"]["driver"]["rules"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(merged(&["a.py:1:1: unformatted\n", ""]), None);
    }
}
