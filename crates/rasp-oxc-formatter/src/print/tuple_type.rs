use oxc_allocator::ArenaVec;
use oxc_ast::ast::*;
use oxc_span::GetSpan;

use crate::{
    Format, FormatTrailingCommas,
    ast_nodes::AstNode,
    formatter::{prelude::*, separated::FormatSeparatedIter, trivia::format_dangling_comments},
    write,
};

use super::FormatWrite;

impl<'a> Format<'a, JsFormatContext<'a>> for AstNode<'_, 'a, ArenaVec<'a, TSTupleElement<'a>>> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        let trailing_separator = FormatTrailingCommas::ES5.trailing_separator(f.options());
        let mut join = f.join_nodes_with_soft_line().fits_with_blank_lines();
        for element in FormatSeparatedIter::new(self.iter(), ",")
            .with_trailing_separator(trailing_separator)
        {
            let separator = join.fmt().source_text().next_comma(element.span().end);
            join.entry_with_content_end(separator, separator, &element);
        }
    }
}

impl<'a> FormatWrite<'a> for AstNode<'_, 'a, TSTupleType<'a>> {
    fn write(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(f, "[");

        let element_types = self.element_types();
        if element_types.is_empty() {
            write!(f, [format_dangling_comments(self.span).with_soft_block_indent()]);
        } else {
            write!(f, [group(&soft_block_indent(&element_types))]);
        }

        write!(f, "]");
    }
}
