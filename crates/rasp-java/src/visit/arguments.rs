/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use super::{Data, Id, Kind, MAX_ITEM_LENGTH_FOR_FILLING, Visitor, ZERO};
use crate::ast::{BinaryOp, LiteralKind};
use crate::layout::{Break, BreakMode, Indent};
use crate::literal::string_value;
use crate::text::span;

impl<'a> Visitor<'a, '_> {
    pub(super) fn add_type_arguments(&mut self, types: &[Id], indent: Indent) {
        if types.is_empty() {
            return;
        }
        self.token("<");
        self.builder.open(indent);
        self.builder.fence_comments();
        for (at, ty) in types.iter().enumerate() {
            if at > 0 {
                self.token(",");
                self.builder.break_to_fill(" ");
            }
            self.scan(*ty);
        }
        self.builder.close();
        self.token(">");
    }

    pub(super) fn add_arguments(&mut self, args: &[Id], indent: Indent, hugged_indent: Indent) {
        let tabular = args.len().is_multiple_of(2) && self.tabular_columns(args) == Some(2);
        let hug = match args {
            [arg] if self.is_lambda(*arg) && !self.not_huggable.contains(arg) => Some(*arg),
            _ => None,
        };
        if let Some(arg) = hug {
            let hugged_indent = if self.is_block_lambda(arg) {
                ZERO
            } else {
                hugged_indent
            };
            let point = self.builder.new_hug_point();
            _ = self.hug_points.insert(arg, point);
            self.builder.open_huggable(indent, hugged_indent, point);
        } else {
            self.builder.open(indent);
        }
        self.token("(");
        if args.is_empty() {
        } else if tabular {
            self.builder.forced_break();
            self.builder.open(ZERO);
            for (at, pair) in args.chunks(2).enumerate() {
                if at > 0 {
                    self.token(",");
                    self.builder.forced_break();
                }
                self.builder.open(self.plus(4));
                self.separated(pair, ",", " ");
                self.builder.close();
            }
            self.builder.close();
        } else if let Some((&format, values)) = args.split_first()
            && !values.is_empty()
            && self.is_format_string(format)
        {
            self.builder.break_op("");
            self.builder.open(ZERO);
            self.scan(format);
            self.token(",");
            self.builder.break_op(" ");
            self.builder.open(ZERO);
            self.arg_list(values, false);
            self.builder.close();
            self.builder.close();
        } else {
            self.builder.break_op("");
            self.arg_list(args, hug.is_some());
        }
        self.token(")");
        self.builder.close();
    }

    fn arg_list(&mut self, args: &[Id], hug: bool) {
        if hug {
            self.builder.open_hugged_arguments();
        } else {
            self.builder.open(ZERO);
        }
        let mode = self.fill_mode(args);
        for (at, arg) in args.iter().enumerate() {
            if at > 0 {
                self.token(",");
                self.builder.push_break(Break::new(mode, " ", ZERO));
            }
            self.scan(*arg);
        }
        self.builder.close();
    }

    pub(super) fn fill_mode(&self, items: &[Id]) -> BreakMode {
        let short = items.iter().all(|item| {
            let node = self.node(*item);
            self.builder.actual_size(node.start, node.end) < MAX_ITEM_LENGTH_FOR_FILLING
        });
        if short {
            BreakMode::Fill
        } else {
            BreakMode::Unified
        }
    }

    pub(super) fn is_lambda(&self, id: Id) -> bool {
        matches!(self.data(id), Data::Lambda { .. })
    }

    fn is_block_lambda(&self, id: Id) -> bool {
        matches!(self.data(id), Data::Lambda { body, .. } if self.is_block(*body))
    }

    pub(super) fn do_not_hug(&mut self, call: Id) {
        let args: &'a [Id] = match self.data(self.array_base(call)) {
            Data::MethodInvocation { args, .. } | Data::NewClass { args, .. } => args,
            _ => &[],
        };
        if let [arg] = args
            && self.is_block_lambda(*arg)
        {
            _ = self.not_huggable.insert(*arg);
        }
    }

    fn is_format_string(&self, first: Id) -> bool {
        let mut specifier = false;
        let mut pending = vec![first];
        while let Some(id) = pending.pop() {
            match self.data(id) {
                Data::Binary {
                    op: BinaryOp::Plus,
                    left,
                    right,
                } => pending.extend([*left, *right]),
                Data::Literal {
                    kind: LiteralKind::String | LiteralKind::TextBlock,
                } => {
                    let node = self.node(id);
                    let source = span(self.builder.input.source, node.start, node.end);
                    specifier = specifier || has_format_specifier(&string_value(source));
                }
                _ => return false,
            }
        }
        specifier
    }

    #[expect(
        clippy::integer_division,
        reason = "the division is meant to round down"
    )]
    pub(super) fn tabular_columns(&self, args: &[Id]) -> Option<usize> {
        let (first, rest) = args.split_first()?;
        let column = |id: Id| self.builder.actual_column(self.node(id).start);
        let start = column(*first);
        let mut rows = Vec::new();
        let mut row_start = 0;
        for (at, arg) in rest.iter().enumerate() {
            let at = at + 1;
            let arg_column = column(*arg);
            if arg_column > start {
                continue;
            }
            if rows.is_empty() && self.row_length(args.get(..at)?) <= 1 {
                return None;
            }
            if arg_column != start {
                return None;
            }
            rows.push(args.get(row_start..at)?);
            row_start = at;
        }
        if rows.is_empty() {
            return None;
        }
        rows.push(args.get(row_start..)?);
        let columns = rows.first()?.len();
        if !self.are_parallel(&rows, 0, rows.len()) {
            return None;
        }
        if (1..columns).any(|column| !self.are_parallel(&rows, column, rows.len() / 2 + 1)) {
            return None;
        }
        let (last, middle) = rows.get(1..)?.split_last()?;
        if middle.is_empty() {
            return (columns == last.len()).then_some(columns);
        }
        (middle.iter().all(|row| row.len() == columns) && columns >= last.len()).then_some(columns)
    }

    fn row_length(&self, row: &[Id]) -> usize {
        row.iter()
            .map(|id| match self.data(*id) {
                Data::NewArray {
                    initializers: Some(initializers),
                    ..
                } => self.row_length(initializers),
                _ => 1,
            })
            .sum()
    }

    fn are_parallel(&self, rows: &[&[Id]], column: usize, at_least: usize) -> bool {
        let mut counts: Vec<(Kind, usize)> = Vec::new();
        for id in rows.iter().filter_map(|row| row.get(column)) {
            let kind = match self.data(*id) {
                Data::Unary { expr, .. } => self.kind(*expr),
                _ => self.kind(*id),
            };
            if let Some((_, count)) = counts.iter_mut().find(|(seen, _)| *seen == kind) {
                *count += 1;
            } else {
                counts.push((kind, 1));
            }
        }
        counts.iter().any(|(_, count)| *count >= at_least)
    }
}

fn has_format_specifier(value: &str) -> bool {
    value.contains('%')
        || value
            .as_bytes()
            .windows(3)
            .any(|window| matches!(window, [b'{', digit, b'}'] if digit.is_ascii_digit()))
}
