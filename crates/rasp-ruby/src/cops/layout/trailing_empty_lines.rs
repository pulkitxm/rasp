use crate::cop::{Cop, CopDef, Cx};
use crate::source::is_space;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(TrailingEmptyLines),
    ..CopDef::new("Layout/TrailingEmptyLines")
};

struct TrailingEmptyLines;

impl<'a> Cop<'a> for TrailingEmptyLines {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let text = &cx.src.text;
        if text.is_empty() || text.contains("__END__") || text.ends_with("%\n\n") {
            return;
        }
        let spaces = &text[text.trim_end_matches(is_space).len()..];
        let newlines = spaces.matches('\n').count();
        let is_blank_wanted = cx.is_style("final_blank_line");
        let wanted = 1 + usize::from(is_blank_wanted);
        if newlines == wanted {
            return;
        }
        let end = cx.src.len();
        let begin = end - spaces.len();
        let message = match newlines {
            0 => "Final newline missing.".to_owned(),
            1 => "Trailing blank line missing.".to_owned(),
            _ => {
                let instead = if is_blank_wanted { "instead of 1 " } else { "" };
                let current = newlines - 1;
                format!("{current} trailing blank lines {instead}detected.")
            }
        };
        let offense = cx.range(begin + usize::from(!spaces.is_empty()), end);
        cx.add(offense, message, |fix| {
            fix.replace(cx.range(begin, end), "\n".repeat(wanted));
        });
    }
}
