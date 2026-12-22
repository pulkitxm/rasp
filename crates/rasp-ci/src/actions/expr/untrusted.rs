use super::ExprError;
use super::lexer::Token;
use super::parser::Expr;
use crate::actions::go::{quote, sorted_quotes};

#[derive(Debug)]
struct Input {
    name: &'static str,
    children: &'static [Self],
}

const fn leaf(name: &'static str) -> Input {
    Input {
        name,
        children: &[],
    }
}

const fn branch(name: &'static str, children: &'static [Input]) -> Input {
    Input { name, children }
}

const TITLE_AND_BODY: &[Input] = &[leaf("title"), leaf("body")];
const BODY: &[Input] = &[leaf("body")];
const COMMIT: &[Input] = &[
    leaf("message"),
    branch("author", &[leaf("email"), leaf("name")]),
];

static ROOT: Input = branch(
    "github",
    &[
        branch(
            "event",
            &[
                branch("issue", TITLE_AND_BODY),
                branch(
                    "pull_request",
                    &[
                        leaf("title"),
                        leaf("body"),
                        branch(
                            "head",
                            &[
                                leaf("ref"),
                                leaf("label"),
                                branch("repo", &[leaf("default_branch")]),
                            ],
                        ),
                    ],
                ),
                branch("comment", BODY),
                branch("review", BODY),
                branch("review_comment", BODY),
                branch("pages", &[branch("*", &[leaf("page_name")])]),
                branch("commits", &[branch("*", COMMIT)]),
                branch("head_commit", COMMIT),
                branch("discussion", TITLE_AND_BODY),
            ],
        ),
        leaf("head_ref"),
    ],
);

impl Input {
    fn child(&'static self, name: &str) -> Option<&'static Self> {
        self.children.iter().find(|child| child.name == name)
    }
}

#[derive(Debug, Clone)]
struct Path {
    text: String,
    input: &'static Input,
}

impl Path {
    fn step(&self, input: &'static Input) -> Self {
        Self {
            text: format!("{}.{}", self.text, input.name),
            input,
        }
    }

    fn named(&self, name: &str) -> Option<Self> {
        self.input.child(name).map(|child| self.step(child))
    }
}

#[derive(Debug, Default)]
pub(super) struct Checker {
    filtering_object: bool,
    current: Vec<Path>,
    start: Option<(usize, usize)>,
    safe_calls: usize,
    pub(super) errors: Vec<ExprError>,
}

fn is_safe_call(expr: &Expr<'_>) -> bool {
    matches!(expr, Expr::Call { callee, .. }
        if ["contains", "startswith", "endswith"]
            .iter()
            .any(|safe| callee.eq_ignore_ascii_case(safe)))
}

impl Checker {
    pub(super) fn enter(&mut self, expr: &Expr<'_>) {
        if is_safe_call(expr) {
            self.safe_calls += 1;
        }
    }

    pub(super) fn leave(&mut self, expr: &Expr<'_>) {
        if self.safe_calls > 0 {
            if is_safe_call(expr) {
                self.safe_calls -= 1;
            }
            return;
        }
        match expr {
            Expr::Variable { name, token } => {
                self.end();
                self.variable(name, *token);
            }
            Expr::Property { property, .. } => self.property(property),
            Expr::Index { index, .. } => match index.as_ref() {
                Expr::String { value, .. } => self.property(value),
                _ if self.filtering_object => self.filtering_object = false,
                _ => self.property("*"),
            },
            Expr::Filter { .. } => self.filter(),
            _ => self.end(),
        }
    }

    fn variable(&mut self, name: &str, token: Token<'_>) {
        if name == ROOT.name {
            self.start = Some((token.line, token.column));
            self.current.push(Path {
                text: ROOT.name.to_owned(),
                input: &ROOT,
            });
        }
    }

    fn property(&mut self, name: &str) {
        self.current = self.current.iter().filter_map(|p| p.named(name)).collect();
    }

    fn filter(&mut self) {
        self.filtering_object = true;
        self.current = self
            .current
            .iter()
            .flat_map(|path| {
                path.named("*").map_or_else(
                    || path.input.children.iter().map(|c| path.step(c)).collect(),
                    |element| vec![element],
                )
            })
            .collect();
    }

    pub(super) fn end(&mut self) {
        const ADVICE: &str = "see https://docs.github.com/en/actions/reference/security/secure-use#good-practices-for-mitigating-script-injection-attacks for more details";
        let inputs: Vec<&str> = self
            .current
            .iter()
            .filter(|path| path.input.children.is_empty())
            .map(|path| path.text.as_str())
            .collect();
        let message = match inputs.as_slice() {
            [] => None,
            [input] => Some(format!(
                "{} is potentially untrusted. avoid using it directly in inline scripts. instead, pass it through an environment variable. {ADVICE}",
                quote(input)
            )),
            _ => Some(format!(
                "object filter extracts potentially untrusted properties {}. avoid using the value directly in inline scripts. instead, pass the value through an environment variable. {ADVICE}",
                sorted_quotes(inputs)
            )),
        };
        if let (Some(message), Some((line, column))) = (message, self.start) {
            self.errors.push(ExprError {
                message,
                line,
                column,
            });
        }
        self.start = None;
        self.filtering_object = false;
        self.current.clear();
    }
}
