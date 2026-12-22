use super::{Context, Rule};
use crate::actions::ast::{Job, Pos, Step, Text};
use crate::actions::expr::lexer::Lexer;
use crate::actions::expr::parser::parse;
use crate::actions::expr::sema::is_constant;
use crate::actions::go::{quote, sub};
use crate::actions::report::Reports;

pub(super) struct IfCond;

fn check_expression(pos: Pos, source: &str, out: &mut Reports) {
    let source = source.trim();
    let terminated = format!("{source}}}}}");
    if parse(&mut Lexer::new(&terminated)).is_ok_and(|expr| is_constant(&expr)) {
        out.add(
            pos,
            format!(
                "constant expression {} in condition. remove the if: section",
                quote(source)
            ),
        );
    }
}

fn check(condition: Option<&Text>, out: &mut Reports) {
    let Some(condition) = condition else {
        return;
    };
    let value = condition.value.as_str();
    let (Some(start), Some(end)) = (value.find("${{"), value.find("}}")) else {
        return check_expression(condition.pos, value, out);
    };
    if start > 0 || end + 2 < value.len() || value.matches("${{").count() > 1 {
        out.add(
            condition.pos,
            format!(
                "if: condition {} is always evaluated to true because extra characters are around ${{{{ }}}}",
                quote(value)
            ),
        );
    } else {
        check_expression(condition.pos, sub(value, start + 3, end), out);
    }
}

impl<'a> Rule<'a> for IfCond {
    fn job_pre(&mut self, _cx: &mut Context<'a>, job: &'a Job, out: &mut Reports) {
        check(job.condition.as_ref(), out);
        check(
            job.snapshot.as_ref().and_then(|s| s.condition.as_ref()),
            out,
        );
    }

    fn step(&mut self, _cx: &mut Context<'a>, step: &'a Step, out: &mut Reports) {
        check(step.condition.as_ref(), out);
    }
}
