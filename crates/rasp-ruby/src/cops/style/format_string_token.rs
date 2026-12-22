use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::format_string::{FormatSequence, TokenStyle, format_sequences};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str],
    autocorrect: true,
    make: |cx| {
        Box::new(FormatStringToken {
            patterns: AllowedPatterns::new(cx),
        })
    },
    ..CopDef::new("Style/FormatStringToken")
};

struct FormatStringToken {
    patterns: AllowedPatterns,
}

const fn describe(style: &str) -> &'static str {
    match style.as_bytes() {
        b"annotated" => "annotated tokens (like `%<foo>s`)",
        b"template" => "template tokens (like `%{foo}`)",
        _ => "unannotated tokens (like `%s`)",
    }
}

fn is_in_typical_context(node: Node<'_>) -> bool {
    node.parent()
        .filter(|parent| parent.is(Kind::Send))
        .is_some_and(|parent| {
            if parent.is_method("%") {
                parent.child_count() == 3 && parent.receiver() == Some(node)
            } else {
                parent.is_method_in(&["format", "sprintf", "printf"])
                    && parent.first_argument() == Some(node)
            }
        })
}

fn is_format_string_context(node: Node<'_>) -> bool {
    is_in_typical_context(node)
        || node
            .ancestors()
            .any(|n| n.is(Kind::Dstr) && is_in_typical_context(n))
}

fn contents(node: Node<'_>) -> Range<'_> {
    if let Some(body) = node.loc(LocKey::HeredocBody) {
        body
    } else if node.loc_begin().is_some() {
        node.range().adjust(1, -1)
    } else {
        node.range()
    }
}

fn is_correctable(cx: &Cx<'_>, sequence: &FormatSequence<'_>) -> bool {
    sequence.kind == Some("s") || !cx.is_style("template")
}

fn is_allowed_unannotated(cx: &Cx<'_>, sequences: &[FormatSequence<'_>]) -> bool {
    let maximum = cx.config.int("MaxUnannotatedPlaceholdersAllowed");
    sequences
        .iter()
        .all(|s| s.style() == TokenStyle::Unannotated)
        && (usize::try_from(maximum.unwrap_or(0)).is_ok_and(|max| sequences.len() <= max)
            || sequences.iter().any(|s| !is_correctable(cx, s)))
}

fn corrected(sequence: &FormatSequence<'_>, style: &str) -> Option<String> {
    let name = sequence.name?;
    let flags = &sequence.flags;
    let width = sequence.width.unwrap_or_default();
    let precision = sequence.precision.unwrap_or_default();
    match style {
        "annotated" => {
            let kind = if sequence.style() == TokenStyle::Template {
                "s"
            } else {
                sequence.kind.unwrap_or_default()
            };
            Some(format!("%<{name}>{flags}{width}{precision}{kind}"))
        }
        "template" => Some(format!("%{flags}{width}{precision}{{{name}}}")),
        _ => None,
    }
}

impl FormatStringToken {
    fn is_allowed<'a>(&self, cx: &Cx<'a>, node: Node<'a>) -> bool {
        node.ancestor_of(&[Kind::Send]).is_some_and(|send| {
            is_allowed_method(cx.config, send.method_name())
                || self.patterns.matches(cx, send.method_name())
        })
    }
}

impl<'a> Cop<'a> for FormatStringToken {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let has_percent = node.child(0).bytes().is_some_and(|v| v.contains(&b'%'));
        if !has_percent
            || node.ancestor_of(&[Kind::Xstr, Kind::Regexp]).is_some()
            || self.is_allowed(cx, node)
            || node.source() == "__FILE__"
        {
            return;
        }
        let contents = contents(node);
        let is_conservative = cx.config.str("Mode") == Some("conservative");
        let is_typical = is_in_typical_context(node);
        let mut sequences = format_sequences(contents.source());
        sequences.retain(|sequence| {
            let is_strict = is_conservative || sequence.style() == TokenStyle::Unannotated;
            !sequence.is_percent() && (is_typical || !is_strict)
        });
        if sequences.is_empty() || is_allowed_unannotated(cx, &sequences) {
            return;
        }
        let has_context = is_format_string_context(node);
        for sequence in &sequences {
            let detected = sequence.style().name();
            if detected == cx.style() || !is_correctable(cx, sequence) {
                continue;
            }
            let begin = contents.begin_pos();
            let range = cx.range(begin + sequence.begin, begin + sequence.end);
            let message = format!(
                "Prefer {} over {}.",
                describe(cx.style()),
                describe(detected)
            );
            cx.add(range, message, |fix| {
                if has_context && let Some(text) = corrected(sequence, cx.style()) {
                    fix.replace(range, text);
                }
            });
        }
    }
}
