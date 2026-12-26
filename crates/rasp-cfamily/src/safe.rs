use crate::budget::{self, Limits, Spent};
use crate::style::FormatStyle;
use crate::tool::{Outcome, format_with_style, resolve};
use crate::verify::{first_difference, touches_only_comment_space};
use std::fmt;
use std::panic::resume_unwind;
use std::path::Path;
use std::thread;

const PASSES: usize = 128;
const DRIFTING_PASSES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Spent(Spent),
    Refused(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Spent(spent) => write!(f, "the formatter {spent}"),
            Self::Refused(reason) => f.write_str(reason),
        }
    }
}

pub fn format(path: &Path, code: &str, limits: Limits) -> Result<Outcome, Failure> {
    on_a_large_stack(limits.stack.unwrap_or(budget::STACK), || {
        rasp_crash::rehearse("inside clang-format", path);
        budget::start(limits);
        let result = settle(path, code);
        budget::spent().map_or_else(
            || result.map_err(Failure::Refused),
            |spent| Err(Failure::Spent(spent)),
        )
    })
}

fn on_a_large_stack<T: Send>(
    stack: usize,
    work: impl FnOnce() -> Result<T, Failure> + Send,
) -> Result<T, Failure> {
    thread::scope(|scope| {
        thread::Builder::new()
            .stack_size(stack)
            .spawn_scoped(scope, rasp_crash::carried(work))
            .map_err(|error| Failure::Refused(error.to_string()))?
            .join()
            .unwrap_or_else(|crash| resume_unwind(crash))
    })
}

fn settle(path: &Path, code: &str) -> Result<Outcome, String> {
    if code.is_empty() {
        return Ok(Outcome::Formatted(String::new()));
    }
    let Some(mut style) = resolve(path, code)? else {
        return Ok(Outcome::Ignored);
    };
    let name = path.to_string_lossy();
    let first_style = style.clone();
    let mut result = fixpoint(&style, code, &name)?;
    for _ in 0..PASSES {
        if result == code || result.is_empty() {
            break;
        }
        let next_style = resolve(path, &result)?.unwrap_or_else(|| style.clone());
        if next_style == style {
            break;
        }
        style = next_style;
        result = fixpoint(&style, &result, &name)?;
    }
    if result != code
        && let Some(difference) = first_difference(&first_style, code, &result)
    {
        return Err(format!(
            "formatting would change the code, the file is left as it is: {difference}"
        ));
    }
    Ok(Outcome::Formatted(result))
}

fn fixpoint(style: &FormatStyle, code: &str, name: &str) -> Result<String, String> {
    let mut seen: Vec<String> = Vec::new();
    let mut current = code.to_owned();
    let mut drifts_from = None;
    loop {
        let next = format_with_style(style, &current, name)?;
        if next == current {
            return Ok(next);
        }
        if let Some(at) = seen.iter().position(|text| *text == next) {
            return Ok(seen
                .drain(at..)
                .min_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)))
                .unwrap_or(next));
        }
        if !touches_only_comment_space(style, &current, &next) {
            drifts_from = None;
        } else if drifts_from.is_none() {
            drifts_from = Some(seen.len());
        }
        budget::reserve(next.len());
        seen.push(current);
        current = next;
        match drifts_from {
            Some(from) if seen.len() - from >= DRIFTING_PASSES => {
                return Ok(seen.swap_remove(from));
            }
            None if seen.len() >= PASSES => {
                return Err("the layout does not settle, the file is left as it is".to_owned());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::on_a_large_stack;

    #[test]
    #[should_panic(expected = "a mistake in the formatter")]
    fn a_crash_is_not_hidden() {
        drop(on_a_large_stack::<()>(1 << 20, || {
            panic!("a mistake in the formatter")
        }));
    }
}
