use crate::comment_config::DisabledRange;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::{AllCops, names};
use crate::directive::Directive;

pub static COP: CopDef = CopDef {
    make: |cx| {
        Box::new(MissingCopEnableDirective {
            max: cx.config.float("MaxRangeSize").unwrap_or(f64::INFINITY),
        })
    },
    ..CopDef::new("Lint/MissingCopEnableDirective")
};

struct MissingCopEnableDirective {
    max: f64,
}

fn size(range: &DisabledRange<'_>) -> f64 {
    if range.first == i64::MIN || range.last == i64::MAX {
        f64::INFINITY
    } else {
        i32::try_from(range.last - range.first).map_or(f64::INFINITY, f64::from)
    }
}

fn is_config_disabled(cx: &Cx<'_>, cop: &str, range: &DisabledRange<'_>) -> bool {
    range.first == i64::MIN || (range.last == i64::MAX && !cx.all.status(cop).is_true())
}

impl MissingCopEnableDirective {
    fn message(&self, cop: &str, directive: &Directive<'_>) -> String {
        let is_department = directive
            .department_names(&AllCops)
            .iter()
            .any(|department| cop.starts_with(department));
        let subject = if is_department {
            let department = cop.split('/').next().unwrap_or(cop);
            format!("{department} department")
        } else {
            format!("{cop} cop")
        };
        if self.max.is_infinite() {
            let enable = if directive.is_push() { "pop" } else { "enable" };
            format!("Re-enable {subject} with `# rubocop:{enable}` after disabling it.")
        } else {
            format!(
                "Re-enable {subject} within {} lines after disabling it.",
                self.max
            )
        }
    }
}

impl<'a> Cop<'a> for MissingCopEnableDirective {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for (cop, ranges) in &cx.comment_config.ranges {
            for range in ranges {
                if range
                    .directive
                    .is_some_and(|directive| directive.is_disable_next() || directive.is_next())
                    || size(range) < self.max + 2.0
                    || !names().contains(&cop.as_str())
                    || is_config_disabled(cx, cop, range)
                {
                    continue;
                }
                let Some(directive) = range.directive else {
                    cx.abort();
                    return;
                };
                cx.offense(directive.comment, self.message(cop, &directive));
            }
        }
    }
}
