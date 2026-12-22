use crate::budget::{self, Limits};
use crate::tool::{Outcome, format_once};
use crate::verify::first_difference;
use std::path::Path;
use std::thread;

const STACK: usize = 256 << 20;
const PASSES: usize = 16;

pub fn format(path: &Path, code: &str, limits: Limits) -> Result<Outcome, String> {
    thread::scope(|scope| {
        thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, || {
                budget::start(limits);
                settle(path, code)
            })
            .map_err(|error| error.to_string())?
            .join()
            .map_err(|_| "the formatter stopped on this file, it is left as it is".to_string())?
    })
}

fn settle(path: &Path, code: &str) -> Result<Outcome, String> {
    let mut seen: Vec<String> = Vec::new();
    let mut current = code.to_string();
    let result = loop {
        let next = match format_once(path, &current)? {
            Outcome::Formatted(next) => next,
            Outcome::Ignored => return Ok(Outcome::Ignored),
        };
        if next == current {
            break next;
        }
        if let Some(at) = seen.iter().position(|text| *text == next) {
            break seen.drain(at..).min().unwrap_or(next);
        }
        if seen.len() == PASSES {
            return Err("the layout does not settle, the file is left as it is".to_string());
        }
        seen.push(next.clone());
        current = next;
    };
    if result != code {
        let style = crate::config::style_for_file(path, code)?;
        let difference = first_difference(&style, code, &result);
        if let Some(spent) = budget::spent() {
            return Err(format!("the formatter {spent}"));
        }
        if let Some(difference) = difference {
            return Err(format!(
                "formatting would change the code, the file is left as it is: {difference}"
            ));
        }
    }
    Ok(Outcome::Formatted(result))
}
