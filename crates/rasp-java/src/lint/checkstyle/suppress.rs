use crate::lint::{File, Finding};

pub(super) fn filter(file: &File<'_>, found: &mut Vec<Finding>) {
    text_blocks(file, found);
}

fn text_blocks(file: &File<'_>, found: &mut Vec<Finding>) {
    let mut line_length = vec![false; file.line_count()];
    let mut indentation = vec![false; file.line_count()];
    let (mut in_text, mut at_margin) = (false, false);
    for index in 0..file.line_count() {
        let text = file.line_text(index);
        let closes = text
            .trim_start()
            .strip_prefix("\"\"\"")
            .is_some_and(|rest| !rest.is_empty());
        if text.trim_end().ends_with("\"\"\"") {
            in_text = true;
        } else if closes {
            in_text = false;
        }
        if text.starts_with("\"\"\"") {
            at_margin = true;
        } else if !text.is_empty() {
            at_margin = false;
        }
        line_length[index] = in_text;
        indentation[index] = at_margin;
    }
    found.retain(|finding| {
        let index = finding.line as usize - 1;
        match finding.rule {
            "LineLength" => !line_length[index],
            "Indentation" => !indentation[index],
            _ => true,
        }
    });
}
