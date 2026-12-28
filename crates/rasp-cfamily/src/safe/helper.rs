use std::any::Any;
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use super::{Failure, Text, format_here};
use crate::budget::{self, Limits};

type Work = fn(&Path, &str, Limits) -> Result<Text, Failure>;
type Question = (PathBuf, String, Limits, Option<rasp_crash::Work>);
type Crash = Box<dyn Any + Send>;
type Answer = Result<Result<Text, Failure>, Crash>;

const LARGE: usize = 1 << 20;

struct Helper {
    questions: Sender<Question>,
    answers: Receiver<(Answer, bool)>,
    stack: usize,
}

thread_local! {
    static HELPER: RefCell<Option<Helper>> = const { RefCell::new(None) };
}

impl Helper {
    fn start(stack: usize, format: Work) -> Result<Self, Failure> {
        let (questions, asked) = channel::<Question>();
        let (answer, answers) = channel();
        let listen = move || {
            for (path, code, limits, work) in asked {
                let result = catch_unwind(AssertUnwindSafe(|| {
                    let _working = rasp_crash::carry_on(work);
                    format(&path, &code, limits)
                }));
                let ends = result.is_err() || budget::went_deep() || code.len() > LARGE;
                drop((path, code));
                if answer.send((result, ends)).is_err() || ends {
                    break;
                }
            }
        };
        thread::Builder::new()
            .stack_size(stack)
            .spawn(listen)
            .map_err(|error| Failure::Refused(error.to_string()))
            .map(drop)?;
        Ok(Self {
            questions,
            answers,
            stack,
        })
    }

    fn ask(&self, path: &Path, code: &str, limits: Limits) -> Option<(Answer, bool)> {
        self.questions
            .send((
                path.to_owned(),
                code.to_owned(),
                limits,
                rasp_crash::current(),
            ))
            .ok()?;
        self.answers.recv().ok()
    }
}

pub(super) fn run(path: &Path, code: &str, limits: Limits) -> Result<Text, Failure> {
    run_with(format_here, path, code, limits)
}

fn run_with(format: Work, path: &Path, code: &str, limits: Limits) -> Result<Text, Failure> {
    let stack = limits.stack.unwrap_or(budget::STACK);
    let known = HELPER.try_with(RefCell::take).ok().flatten();
    let helper = match known.filter(|helper| helper.stack == stack) {
        Some(helper) => helper,
        None => Helper::start(stack, format)?,
    };
    let Some((answer, ends)) = helper.ask(path, code, limits) else {
        return Err(Failure::Refused("the formatter ended early".to_owned()));
    };
    if !ends {
        _ = HELPER.try_with(|kept| kept.replace(Some(helper)));
    }
    answer.unwrap_or_else(|crash| resume_unwind(crash))
}

#[cfg(test)]
mod tests {
    use super::{HELPER, run, run_with};
    use crate::budget::Limits;
    use crate::tool::Outcome;
    use std::path::Path;

    fn keeps_its_helper(code: &str) -> bool {
        let folder = tempfile::tempdir().unwrap();
        drop(run(&folder.path().join("a.c"), code, Limits::default()));
        HELPER.with_borrow(Option::is_some)
    }

    #[test]
    fn a_helper_is_kept_until_code_was_deep_or_large() {
        assert!(keeps_its_helper("int  a;\n"));
        assert!(keeps_its_helper("int  b;\n"));
        assert!(!keeps_its_helper(&format!(
            "int x = {}1;\n",
            "(".repeat(20_000)
        )));
        assert!(keeps_its_helper("int  a;\n"));
        let large = "int  a;\n".repeat(150_000);
        let text = run(Path::new("a.c"), &large, Limits::default()).unwrap();
        assert!(matches!(text.outcome, Outcome::Formatted(text) if text.len() < large.len()));
        assert!(HELPER.with_borrow(Option::is_none));
    }

    #[test]
    #[should_panic(expected = "a mistake in the formatter")]
    fn a_crash_is_not_hidden() {
        let crash = |_: &Path, _: &str, _: Limits| panic!("a mistake in the formatter");
        drop(run_with(crash, Path::new("a.c"), "", Limits::default()));
    }

    #[test]
    fn another_stack_starts_another_helper() {
        for stack in [Some(8 << 20), None, Some(16 << 20)] {
            let limits = Limits {
                stack,
                ..Limits::default()
            };
            let text = run(Path::new("a.c"), "int  a;\n", limits).unwrap();
            assert_eq!(text.outcome, Outcome::Formatted("int a;\n".to_owned()));
        }
    }
}
