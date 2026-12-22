use std::rc::Rc;

use super::{Context, Rule};
use crate::actions::ast::{
    Job, Matrix, MatrixCombination, MatrixRow, Pos, Raw, RawKind, Text, contains_expression,
};
use crate::actions::expr::lexer::Lexer;
use crate::actions::expr::parser::{Expr, parse};
use crate::actions::glob::match_label;
use crate::actions::go::{from, quote, quotes};
use crate::actions::report::Reports;

const UBUNTU_22: u32 = 1;
const UBUNTU_24: u32 = 1 << 1;
const MACOS_14: u32 = 1 << 2;
const MACOS_14_LARGE: u32 = 1 << 3;
const MACOS_14_XLARGE: u32 = 1 << 4;
const MACOS_15: u32 = 1 << 5;
const MACOS_15_INTEL: u32 = 1 << 6;
const MACOS_15_LARGE: u32 = 1 << 7;
const MACOS_15_XLARGE: u32 = 1 << 8;
const MACOS_26: u32 = 1 << 9;
const MACOS_26_INTEL: u32 = 1 << 10;
const MACOS_26_LARGE: u32 = 1 << 11;
const MACOS_26_XLARGE: u32 = 1 << 12;
const WINDOWS_2022: u32 = 1 << 13;
const WINDOWS_2025: u32 = 1 << 14;
const WINDOWS_2025_VS2026: u32 = 1 << 15;
const WINDOWS_11_ARM: u32 = 1 << 16;
const ANY_LINUX: u32 = UBUNTU_22 | UBUNTU_24;
const ANY_WINDOWS: u32 = WINDOWS_2022 | WINDOWS_2025 | WINDOWS_2025_VS2026 | WINDOWS_11_ARM;
const ANY_MACOS: u32 = MACOS_14
    | MACOS_14_LARGE
    | MACOS_14_XLARGE
    | MACOS_15
    | MACOS_15_INTEL
    | MACOS_15_LARGE
    | MACOS_15_XLARGE
    | MACOS_26
    | MACOS_26_INTEL
    | MACOS_26_LARGE
    | MACOS_26_XLARGE;

const HOSTED: [(&str, u32); 29] = [
    ("windows-latest", WINDOWS_2022),
    ("windows-latest-8-cores", WINDOWS_2022),
    ("windows-2025", WINDOWS_2025),
    ("windows-2025-vs2026", WINDOWS_2025_VS2026),
    ("windows-2022", WINDOWS_2022),
    ("windows-11-arm", WINDOWS_11_ARM),
    ("ubuntu-slim", UBUNTU_24),
    ("ubuntu-latest", UBUNTU_24),
    ("ubuntu-latest-4-cores", UBUNTU_24),
    ("ubuntu-latest-8-cores", UBUNTU_24),
    ("ubuntu-latest-16-cores", UBUNTU_24),
    ("ubuntu-24.04", UBUNTU_24),
    ("ubuntu-24.04-arm", UBUNTU_24),
    ("ubuntu-22.04", UBUNTU_22),
    ("ubuntu-22.04-arm", UBUNTU_22),
    ("macos-latest", MACOS_15),
    ("macos-latest-xlarge", MACOS_15_XLARGE),
    ("macos-latest-large", MACOS_15_LARGE),
    ("macos-26-intel", MACOS_26_INTEL),
    ("macos-26-xlarge", MACOS_26_XLARGE),
    ("macos-26-large", MACOS_26_LARGE),
    ("macos-26", MACOS_26),
    ("macos-15-intel", MACOS_15_INTEL),
    ("macos-15-xlarge", MACOS_15_XLARGE),
    ("macos-15-large", MACOS_15_LARGE),
    ("macos-15", MACOS_15),
    ("macos-14-xlarge", MACOS_14_XLARGE),
    ("macos-14-large", MACOS_14_LARGE),
    ("macos-14", MACOS_14),
];
const SELF_HOSTED: [&str; 4] = ["self-hosted", "x64", "arm", "arm64"];
const SELF_HOSTED_OS: [(&str, u32); 3] = [
    ("linux", ANY_LINUX),
    ("macos", ANY_MACOS),
    ("windows", ANY_WINDOWS),
];

struct Label<'a> {
    value: &'a str,
    pos: Pos,
}

#[derive(Default)]
pub(super) struct RunnerLabel<'a> {
    seen: Vec<(u32, Label<'a>)>,
}

fn matrix_labels<'a>(label: &Text, matrix: Option<&'a Matrix>) -> Vec<Label<'a>> {
    let Some(matrix) = matrix.filter(|_| label.is_expression_assigned()) else {
        return Vec::new();
    };
    let source = from(label.value.trim(), 3);
    let Ok(Expr::Property { receiver, property }) = parse(&mut Lexer::new(source)) else {
        return Vec::new();
    };
    if !matches!(receiver.as_ref(), Expr::Variable { name, .. } if name == "matrix") {
        return Vec::new();
    }
    let as_label = |raw: &'a Rc<Raw>| match &raw.kind {
        RawKind::Scalar(value) if !contains_expression(value) => Some(Label {
            value,
            pos: raw.pos,
        }),
        _ => None,
    };
    let rows = matrix.rows.get(&property).into_iter();
    let included = matrix
        .include
        .iter()
        .flat_map(|include| &include.combinations);
    rows.flat_map(MatrixRow::values)
        .chain(included.filter_map(|combination| match combination {
            MatrixCombination::Assigns(assigns) => assigns.get(&property).map(|a| &a.value),
            MatrixCombination::Expression(_) => None,
        }))
        .filter_map(as_label)
        .collect()
}

fn verify(cx: &Context<'_>, label: &Label<'_>, out: &mut Reports) -> u32 {
    let configured = cx.config.map_or(&[][..], |config| &config.labels);
    if !cx.budget.spend(HOSTED.len() + configured.len()) {
        return 0;
    }
    let lower = label.value.to_lowercase();
    if let Some((_, systems)) = HOSTED
        .iter()
        .chain(&SELF_HOSTED_OS)
        .find(|(name, _)| *name == lower)
    {
        return *systems;
    }
    if SELF_HOSTED.contains(&lower.as_str()) {
        return 0;
    }
    for pattern in configured {
        match match_label(pattern, label.value) {
            Some(true) => return 0,
            Some(false) => {}
            None => {
                out.add(
                    label.pos,
                    format!(
                        "label pattern {} is an invalid glob. kindly check list of labels in actionlint.yaml config file: syntax error in pattern",
                        quote(pattern)
                    ),
                );
                return 0;
            }
        }
    }
    let available = HOSTED
        .iter()
        .map(|(name, _)| *name)
        .chain(SELF_HOSTED)
        .chain(SELF_HOSTED_OS.iter().map(|(name, _)| *name))
        .chain(configured.iter().map(String::as_str));
    out.add(
        label.pos,
        format!(
            "label {} is unknown. available labels are {}. if it is a custom label for self-hosted runner, set list of labels in actionlint.yaml config file",
            quote(label.value),
            quotes(available)
        ),
    );
    0
}

impl<'a> RunnerLabel<'a> {
    fn check_all(&mut self, cx: &Context<'a>, labels: Vec<Label<'a>>, out: &mut Reports) {
        let mut verified: Vec<(u32, Label<'a>)> = labels
            .into_iter()
            .map(|label| (verify(cx, &label, out), label))
            .collect();
        verified.retain(|(systems, label)| {
            if *systems == 0 {
                return false;
            }
            let conflict = self.seen.iter().find(|(seen, _)| seen & systems == 0);
            if let Some((_, other)) = conflict {
                out.add(
                    label.pos,
                    format!(
                        "label {} conflicts with label {} defined at {}. note: to run your job on each workers, use matrix",
                        quote(label.value),
                        quote(other.value),
                        other.pos
                    ),
                );
            }
            conflict.is_none()
        });
        for (systems, label) in verified {
            if !self.seen.iter().any(|(seen, _)| *seen == systems) {
                self.seen.push((systems, label));
            }
        }
    }
}

impl<'a> Rule<'a> for RunnerLabel<'a> {
    fn job_pre(&mut self, cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        let Some(runner) = &job.runs_on else {
            return;
        };
        let matrix = job.strategy.as_ref().and_then(|s| s.matrix.as_ref());
        self.seen.clear();
        for label in runner.labels_expression.iter().chain(&runner.labels) {
            let labels = if label.contains_expression() {
                matrix_labels(label, matrix.filter(|_| !cx.budget.is_spent()))
            } else {
                vec![Label {
                    value: &label.value,
                    pos: label.pos,
                }]
            };
            if runner.labels.len() == 1 {
                for label in &labels {
                    _ = verify(cx, label, out);
                }
            } else {
                self.check_all(cx, labels, out);
            }
        }
    }
}
