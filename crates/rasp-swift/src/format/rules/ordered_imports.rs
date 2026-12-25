use rustc_hash::FxHashMap;

use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::{has_any_comments, joined};
use crate::syntax::{
    AttributeSyntax, CodeBlockItemListSyntax, CodeBlockItemSyntax, IdentifierTypeSyntax,
    IfConfigClauseSyntax, IfConfigDeclSyntax, ImportDeclSyntax, Kinds, SourceFileSyntax, Syntax,
    SyntaxCollection, SyntaxKind, SyntaxNode, SyntaxRewriter, TriviaPiece,
};

const FILE_IGNORE_DIRECTIVE: &str = "swift-format-ignore-file";

#[derive(Debug)]
pub struct OrderedImports<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for OrderedImports<'a> {
    const NAME: &'static str = "OrderedImports";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::SourceFile]);
    const PROMISE: Promise = Promise::MovedImports;

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let Some(source_file) = node.as_::<SourceFileSyntax<'a>>() else {
            return self.visit_children(node);
        };
        let statements = self.order_imports(source_file.statements());
        node.with(SourceFileSyntax::STATEMENTS, Some(statements.syntax()))
    }
}

impl<'a> OrderedImports<'a> {
    fn order_imports(
        &self,
        code_block_item_list: CodeBlockItemListSyntax<'a>,
    ) -> CodeBlockItemListSyntax<'a> {
        let configuration = self.context.config.ordered_imports;
        let mut formatted_lines = Vec::new();
        let mut section = Section::default();
        let mut at_start_of_file = true;
        for mut line in generate_lines(code_block_item_list, self.context) {
            if line.is_unsortable_import() {
                formatted_lines.extend(std::mem::take(&mut section).formatted_lines());
                formatted_lines.push(line);
                formatted_lines.push(Line::default());
                continue;
            }
            if at_start_of_file {
                match line.line_type() {
                    LineType::Comment if !line.is_file_ignore_directive() => {
                        section.comment_buffer.push(line);
                        continue;
                    }
                    LineType::Comment | LineType::BlankLine => {
                        section.file_header.append(&mut section.comment_buffer);
                        section.file_header.push(line);
                        continue;
                    }
                    _ => at_start_of_file = false,
                }
            }
            if configuration.include_conditional_imports {
                self.order_conditional_imports(&mut line);
            }
            section.append(line, configuration.should_group_imports);
        }
        formatted_lines.extend(section.formatted_lines());
        code_block_item_list.with_elements(&convert_to_code_block_items(formatted_lines))
    }

    fn order_conditional_imports(&self, line: &mut Line<'a>) {
        let Some(LineSyntax::IfConfigCodeBlock(code_block)) = line.syntax else {
            return;
        };
        let Some(if_config) = code_block.item().as_::<IfConfigDeclSyntax<'a>>() else {
            return;
        };
        let clauses: Vec<_> = if_config
            .clauses()
            .iter()
            .map(|clause| self.ordering_imports_in_clause(clause))
            .collect();
        let clauses = if_config.clauses().with_elements(&clauses);
        let if_config = if_config.with(IfConfigDeclSyntax::CLAUSES, Some(clauses.syntax()));
        line.syntax = Some(LineSyntax::IfConfigCodeBlock(
            self.context
                .arena
                .node(SyntaxKind::CodeBlockItem, &[Some(if_config.raw()), None]),
        ));
    }

    fn ordering_imports_in_clause(
        &self,
        clause: IfConfigClauseSyntax<'a>,
    ) -> IfConfigClauseSyntax<'a> {
        let statements = clause
            .elements()
            .and_then(|elements| elements.as_::<CodeBlockItemListSyntax<'a>>());
        let Some(statements) = statements else {
            return clause;
        };
        let ordered = self.order_imports(statements);
        let leading_trivia = joined(
            self.context.arena,
            &[TriviaPiece::Newlines(1)],
            ordered.leading_trivia(),
        );
        let ordered = ordered.with_leading_trivia(leading_trivia);
        IfConfigClauseSyntax::cast_unchecked(
            clause.with(IfConfigClauseSyntax::ELEMENTS, Some(ordered)),
        )
    }
}

#[derive(Default)]
struct Section<'a> {
    regular_imports: Vec<Line<'a>>,
    declaration_imports: Vec<Line<'a>>,
    implementation_only_imports: Vec<Line<'a>>,
    testable_imports: Vec<Line<'a>>,
    code_blocks: Vec<Line<'a>>,
    file_header: Vec<Line<'a>>,
    comment_buffer: Vec<Line<'a>>,
}

impl<'a> Section<'a> {
    fn append(&mut self, line: Line<'a>, should_group_imports: bool) {
        let group = match line.line_type() {
            LineType::Comment => {
                self.comment_buffer.push(line);
                return;
            }
            LineType::CodeBlock | LineType::BlankLine => &mut self.code_blocks,
            LineType::DeclarationImport if should_group_imports => &mut self.declaration_imports,
            LineType::ImplementationOnlyImport if should_group_imports => {
                &mut self.implementation_only_imports
            }
            LineType::TestableImport if should_group_imports => &mut self.testable_imports,
            LineType::RegularImport
            | LineType::DeclarationImport
            | LineType::ImplementationOnlyImport
            | LineType::TestableImport => &mut self.regular_imports,
        };
        group.append(&mut self.comment_buffer);
        group.push(line);
    }

    fn formatted_lines(mut self) -> Vec<Line<'a>> {
        self.code_blocks.append(&mut self.comment_buffer);
        let is_blank = |line: &Line<'a>| line.line_type() == LineType::BlankLine;
        if self.file_header.first().is_some_and(is_blank) {
            drop(self.file_header.remove(0));
        }
        if self.file_header.last().is_some_and(is_blank) {
            self.file_header.truncate(self.file_header.len() - 1);
        }
        format_code_blocks(&mut self.code_blocks);
        join_lines([
            self.file_header,
            format_imports(self.regular_imports),
            format_imports(self.declaration_imports),
            format_imports(self.implementation_only_imports),
            format_imports(self.testable_imports),
            self.code_blocks,
        ])
    }
}

struct CommentedImport<'a> {
    import: Line<'a>,
    comments: Vec<Line<'a>>,
}

fn format_imports(imports: Vec<Line<'_>>) -> Vec<Line<'_>> {
    let mut commented_imports: Vec<CommentedImport<'_>> = Vec::new();
    let mut visited_imports: FxHashMap<String, usize> = FxHashMap::default();
    let mut comment_buffer = Vec::new();
    for line in imports {
        match line.line_type() {
            LineType::Comment => {
                comment_buffer.push(line);
                continue;
            }
            LineType::CodeBlock | LineType::BlankLine => continue,
            _ => {}
        }
        let fully_qualified_import = line.fully_qualified_import();
        let duplicate = visited_imports
            .get(&fully_qualified_import)
            .and_then(|index| commented_imports.get_mut(*index));
        if let Some(duplicate) = duplicate
            && (duplicate.import.trailing_trivia.is_empty() || line.trailing_trivia.is_empty())
        {
            duplicate.comments.append(&mut comment_buffer);
            if !line.trailing_trivia.is_empty() {
                duplicate.import = line;
            }
            continue;
        }
        let _ = visited_imports.insert(fully_qualified_import, commented_imports.len());
        commented_imports.push(CommentedImport {
            import: line,
            comments: std::mem::take(&mut comment_buffer),
        });
    }
    commented_imports.sort_by_cached_key(|commented| commented.import.import_name());
    commented_imports
        .into_iter()
        .flat_map(|commented| {
            commented
                .comments
                .into_iter()
                .chain(std::iter::once(commented.import))
        })
        .collect()
}

fn format_code_blocks(code_blocks: &mut Vec<Line<'_>>) {
    if let Some(content_index) = code_blocks.iter().position(|line| !line.is_blank_line()) {
        drop(code_blocks.drain(..content_index));
    }
}

fn join_lines<'a>(line_lists: impl IntoIterator<Item = Vec<Line<'a>>>) -> Vec<Line<'a>> {
    let mut output = Vec::new();
    for mut lines in line_lists {
        if lines.is_empty() {
            continue;
        }
        if !output.is_empty() {
            output.push(Line::default());
        }
        output.append(&mut lines);
    }
    output
}

fn generate_lines<'a>(
    code_block_item_list: CodeBlockItemListSyntax<'a>,
    context: &Context<'a>,
) -> Vec<Line<'a>> {
    let mut lines = Vec::new();
    let mut current_line = Line::default();
    for block in code_block_item_list.iter() {
        for piece in block.leading_trivia() {
            if let TriviaPiece::Newlines(count) = piece {
                for _ in 0..*count {
                    lines.push(std::mem::take(&mut current_line));
                }
            } else {
                current_line.leading_trivia.push(*piece);
            }
        }
        if let Some(LineSyntax::NonImportCodeBlocks(existing)) = &mut current_line.syntax
            && !block.item().is::<ImportDeclSyntax<'a>>()
            && !block.item().is::<IfConfigDeclSyntax<'a>>()
        {
            existing.push(block);
        } else {
            if current_line.syntax.is_some() {
                lines.push(std::mem::take(&mut current_line));
            }
            current_line.syntax = Some(LineSyntax::new(block, context));
        }
        current_line
            .trailing_trivia
            .extend_from_slice(block.trailing_trivia());
    }
    lines.push(current_line);
    lines
}

fn convert_to_code_block_items(lines: Vec<Line<'_>>) -> Vec<CodeBlockItemSyntax<'_>> {
    let mut output = Vec::new();
    let mut pending_leading_trivia: Vec<TriviaPiece<'_>> = Vec::new();
    for line in lines {
        pending_leading_trivia.extend_from_slice(&line.leading_trivia);
        for code_block in line.code_blocks() {
            output.push(CodeBlockItemSyntax::cast_unchecked(
                code_block
                    .with_leading_trivia(&pending_leading_trivia)
                    .with_trailing_trivia(&line.trailing_trivia),
            ));
            pending_leading_trivia.clear();
        }
        if let Some(TriviaPiece::Newlines(count)) = pending_leading_trivia.last_mut() {
            *count += 1;
        } else {
            pending_leading_trivia.push(TriviaPiece::Newlines(1));
        }
    }
    output
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LineType {
    RegularImport,
    DeclarationImport,
    ImplementationOnlyImport,
    TestableImport,
    CodeBlock,
    Comment,
    BlankLine,
}

enum LineSyntax<'a> {
    NonImportCodeBlocks(Vec<CodeBlockItemSyntax<'a>>),
    ImportCodeBlock {
        code_block: CodeBlockItemSyntax<'a>,
        sortable: bool,
    },
    IfConfigCodeBlock(CodeBlockItemSyntax<'a>),
}

impl<'a> LineSyntax<'a> {
    fn new(block: CodeBlockItemSyntax<'a>, context: &Context<'a>) -> Self {
        if block.item().is::<ImportDeclSyntax<'a>>() {
            let sortable = !context.is_ignored(OrderedImports::NAME, block.syntax());
            let without_trailing_trivia = block.with_trailing_trivia(&[]);
            return Self::ImportCodeBlock {
                code_block: CodeBlockItemSyntax::cast_unchecked(without_trailing_trivia),
                sortable,
            };
        }
        if block.item().is::<IfConfigDeclSyntax<'a>>() {
            return Self::IfConfigCodeBlock(block);
        }
        Self::NonImportCodeBlocks(vec![block])
    }
}

#[derive(Default)]
struct Line<'a> {
    leading_trivia: Vec<TriviaPiece<'a>>,
    trailing_trivia: Vec<TriviaPiece<'a>>,
    syntax: Option<LineSyntax<'a>>,
}

impl<'a> Line<'a> {
    fn is_blank_line(&self) -> bool {
        self.leading_trivia.is_empty() && self.trailing_trivia.is_empty() && self.syntax.is_none()
    }

    fn is_unsortable_import(&self) -> bool {
        matches!(
            self.syntax,
            Some(LineSyntax::ImportCodeBlock {
                sortable: false,
                ..
            })
        )
    }

    fn is_file_ignore_directive(&self) -> bool {
        self.leading_trivia.iter().any(|piece| match piece {
            TriviaPiece::LineComment(text)
            | TriviaPiece::BlockComment(text)
            | TriviaPiece::DocLineComment(text)
            | TriviaPiece::DocBlockComment(text)
            | TriviaPiece::UnexpectedText(text) => text.contains(FILE_IGNORE_DIRECTIVE),
            _ => false,
        })
    }

    fn code_blocks(&self) -> &[CodeBlockItemSyntax<'a>] {
        match &self.syntax {
            Some(LineSyntax::NonImportCodeBlocks(code_blocks)) => code_blocks,
            Some(
                LineSyntax::ImportCodeBlock { code_block, .. }
                | LineSyntax::IfConfigCodeBlock(code_block),
            ) => std::slice::from_ref(code_block),
            None => &[],
        }
    }

    fn import_decl(&self) -> Option<ImportDeclSyntax<'a>> {
        match self.syntax {
            Some(LineSyntax::ImportCodeBlock { code_block, .. }) => code_block.item().as_(),
            _ => None,
        }
    }

    fn line_type(&self) -> LineType {
        if let Some(import_decl) = self.import_decl() {
            return import_type(import_decl);
        }
        if self.syntax.is_some() {
            LineType::CodeBlock
        } else if has_any_comments(&self.leading_trivia) {
            LineType::Comment
        } else {
            LineType::BlankLine
        }
    }

    fn fully_qualified_import(&self) -> String {
        self.import_decl().map_or_else(String::new, |import_decl| {
            let description = import_decl.with_leading_trivia(&[]).description();
            description.trim().to_owned()
        })
    }

    fn import_name(&self) -> String {
        self.import_decl().map_or_else(String::new, |import_decl| {
            import_decl.path().description().trim().to_owned()
        })
    }
}

fn import_type(import_decl: ImportDeclSyntax<'_>) -> LineType {
    let has_attribute = |name: &str| {
        import_decl.attributes().iter().any(|element| {
            element
                .as_::<AttributeSyntax<'_>>()
                .and_then(|attribute| attribute.attribute_name().as_::<IdentifierTypeSyntax<'_>>())
                .is_some_and(|attribute_name| attribute_name.name().text() == name)
        })
    };
    if has_attribute("testable") {
        LineType::TestableImport
    } else if has_attribute("_implementationOnly") {
        LineType::ImplementationOnlyImport
    } else if import_decl.import_kind_specifier().is_some() {
        LineType::DeclarationImport
    } else {
        LineType::RegularImport
    }
}

#[cfg(test)]
mod tests {
    use super::OrderedImports;
    use crate::format::config::Configuration;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::{assert_exact_formatting, assert_exact_formatting_with};

    const RULE: &str = OrderedImports::NAME;

    #[test]
    fn invalid_imports_order() {
        assert_exact_formatting(
            RULE,
            "import Foundation
// Starts Imports
import Core


// Comment with new lines
import UIKit

@testable import SwiftFormat
import enum Darwin.D.isatty
// Starts Test
@testable import MyModuleUnderTest
// Starts Ind
import func Darwin.C.isatty

// Starts ImplementationOnly
@_implementationOnly import InternalModule

let a = 3
import SwiftSyntax",
            "// Starts Imports
import Core
import Foundation
import SwiftSyntax
// Comment with new lines
import UIKit

// Starts Ind
import func Darwin.C.isatty
import enum Darwin.D.isatty

// Starts ImplementationOnly
@_implementationOnly import InternalModule

// Starts Test
@testable import MyModuleUnderTest
@testable import SwiftFormat

let a = 3",
        );
    }

    #[test]
    fn imports_order_without_module_type() {
        assert_exact_formatting(
            RULE,
            "@testable import SwiftFormat
import func Darwin.D.isatty
@testable import MyModuleUnderTest
import func Darwin.C.isatty

let a = 3",
            "import func Darwin.C.isatty
import func Darwin.D.isatty

@testable import MyModuleUnderTest
@testable import SwiftFormat

let a = 3",
        );
    }

    #[test]
    fn imports_with_attributes() {
        assert_exact_formatting(
            RULE,
            "import Foundation
@preconcurrency import AVFoundation

@preconcurrency @_implementationOnly import InternalModuleC

@_implementationOnly import InternalModuleA

import Core

@testable @preconcurrency import TestServiceB
@preconcurrency @testable import TestServiceA

@_implementationOnly @preconcurrency import InternalModuleB

let a = 3",
            "@preconcurrency import AVFoundation
import Core
import Foundation

@_implementationOnly import InternalModuleA
@_implementationOnly @preconcurrency import InternalModuleB
@preconcurrency @_implementationOnly import InternalModuleC

@preconcurrency @testable import TestServiceA
@testable @preconcurrency import TestServiceB

let a = 3",
        );
    }

    #[test]
    fn imports_order_with_doc_comment() {
        assert_exact_formatting(
            RULE,
            "/// Test imports with comments.
///
/// Comments at the top of the file
/// should be preserved.

// Line comment for import
// Foundation.
import Foundation
// Line comment for Core
import Core
import UIKit

let a = 3",
            "/// Test imports with comments.
///
/// Comments at the top of the file
/// should be preserved.

// Line comment for Core
import Core
// Line comment for import
// Foundation.
import Foundation
import UIKit

let a = 3",
        );
    }

    #[test]
    fn valid_ordered_import() {
        assert_exact_formatting(
            RULE,
            "import CoreLocation
import MyThirdPartyModule
import SpriteKit
import UIKit

import func Darwin.C.isatty

@_implementationOnly import InternalModuleA
@preconcurrency @_implementationOnly import InternalModuleB

@testable import MyModuleUnderTest",
            "import CoreLocation
import MyThirdPartyModule
import SpriteKit
import UIKit

import func Darwin.C.isatty

@_implementationOnly import InternalModuleA
@preconcurrency @_implementationOnly import InternalModuleB

@testable import MyModuleUnderTest",
        );
    }

    #[test]
    fn separated_file_header() {
        assert_exact_formatting(
            RULE,
            "// This is part of the file header.

// So is this.

// Top comment
import Bimport
import Aimport

struct MyStruct {
  // do stuff
}

import HoistMe",
            "// This is part of the file header.

// So is this.

import Aimport
// Top comment
import Bimport
import HoistMe

struct MyStruct {
  // do stuff
}",
        );
    }

    #[test]
    fn non_header_comment() {
        assert_exact_formatting(
            RULE,
            "// Top comment
import Bimport
import Aimport

let A = 123",
            "import Aimport
// Top comment
import Bimport

let A = 123",
        );
    }

    #[test]
    fn multiple_code_blocks_per_line() {
        assert_exact_formatting(
            RULE,
            "import A;import Z;import D;import C;
foo();bar();baz();quxxe();",
            "import A;
import C;
import D;
import Z;

foo();bar();baz();quxxe();",
        );
    }

    #[test]
    fn multiple_code_blocks_with_imports_per_line() {
        assert_exact_formatting(
            RULE,
            "import A;import Z;import D;import C;foo();bar();baz();quxxe();",
            "import A;
import C;
import D;
import Z;

foo();bar();baz();quxxe();",
        );
    }

    #[test]
    fn disable_ordered_imports() {
        assert_exact_formatting(
            RULE,
            "import C
import B
// swift-format-ignore: OrderedImports
import A
let a = 123
import func Darwin.C.isatty

// swift-format-ignore
import a",
            "import B
import C

// swift-format-ignore: OrderedImports
import A

import func Darwin.C.isatty

let a = 123

// swift-format-ignore
import a",
        );
    }

    #[test]
    fn disable_ordered_imports_moving_comments() {
        assert_exact_formatting(
            RULE,
            "import C  // Trailing comment about C
import B
// Comment about ignored A
// swift-format-ignore: OrderedImports
import A  // trailing comment about ignored A
// Comment about Z
import Z
import D
// swift-format-ignore
// Comment about testable testA
@testable import testA
@testable import testZ  // trailing comment about testZ
@testable import testC
// swift-format-ignore
@_implementationOnly import testB
// Comment about Bar
import enum Bar

let a = 2",
            "import B
import C  // Trailing comment about C

// Comment about ignored A
// swift-format-ignore: OrderedImports
import A  // trailing comment about ignored A

import D
// Comment about Z
import Z

// swift-format-ignore
// Comment about testable testA
@testable import testA

@testable import testC
@testable import testZ  // trailing comment about testZ

// swift-format-ignore
@_implementationOnly import testB

// Comment about Bar
import enum Bar

let a = 2",
        );
    }

    #[test]
    fn empty_file() {
        assert_exact_formatting(RULE, "", "");
        assert_exact_formatting(RULE, "// test", "// test");
    }

    #[test]
    fn imports_containing_newlines() {
        assert_exact_formatting(
            RULE,
            "import
  zeta
import Zeta
import
  Alpha
import Beta",
            "import
  Alpha
import Beta
import Zeta
import
  zeta",
        );
    }

    #[test]
    fn removes_duplicate_imports() {
        assert_exact_formatting(
            RULE,
            "import CoreLocation
import UIKit
import CoreLocation
import ZeeFramework
bar()",
            "import CoreLocation
import UIKit
import ZeeFramework

bar()",
        );
    }

    #[test]
    fn duplicate_commented_imports() {
        assert_exact_formatting(
            RULE,
            "import AppKit
// CoreLocation is necessary to get location stuff.
import CoreLocation  // This import must stay.
// UIKit does UI Stuff?
import UIKit
// This is the second CoreLocation import.
import CoreLocation  // The 2nd CL import has a comment here too.
// Comment about ZeeFramework.
import ZeeFramework
import foo
// Second comment about ZeeFramework.
import ZeeFramework  // This one has a trailing comment too.
foo()",
            "import AppKit
// CoreLocation is necessary to get location stuff.
import CoreLocation  // This import must stay.
// This is the second CoreLocation import.
import CoreLocation  // The 2nd CL import has a comment here too.
// UIKit does UI Stuff?
import UIKit
// Comment about ZeeFramework.
// Second comment about ZeeFramework.
import ZeeFramework  // This one has a trailing comment too.
import foo

foo()",
        );
    }

    #[test]
    fn duplicate_ignored_imports() {
        assert_exact_formatting(
            RULE,
            "import AppKit
// swift-format-ignore
import CoreLocation
// Second CoreLocation import here.
import CoreLocation
// Comment about ZeeFramework.
import ZeeFramework
// swift-format-ignore
import ZeeFramework  // trailing comment
foo()",
            "import AppKit

// swift-format-ignore
import CoreLocation

// Second CoreLocation import here.
import CoreLocation
// Comment about ZeeFramework.
import ZeeFramework

// swift-format-ignore
import ZeeFramework  // trailing comment

foo()",
        );
    }

    #[test]
    fn duplicate_attributed_imports() {
        assert_exact_formatting(
            RULE,
            "// exported import of bar
@_exported import bar
@preconcurrency import bar
import bar
import foo
// second import of foo
import foo

// imports an enum
import enum Darwin.D.isatty
// this is a dup
import enum Darwin.D.isatty

@testable import foo

baz()",
            "// exported import of bar
@_exported import bar
@preconcurrency import bar
import bar
// second import of foo
import foo

// imports an enum
// this is a dup
import enum Darwin.D.isatty

@testable import foo

baz()",
        );
    }

    #[test]
    fn conditional_imports_when_enabled() {
        let mut configuration = Configuration::default();
        configuration.ordered_imports.include_conditional_imports = true;
        assert_exact_formatting_with(
            &configuration,
            RULE,
            "import Zebras
import Apples
#if canImport(Darwin)
  import Foundation
  import Darwin
#elseif canImport(Glibc)
  import Glibc
  import Foundation
#endif
import Aardvarks

foo()
bar()
baz()",
            "import Aardvarks
import Apples
import Zebras

#if canImport(Darwin)
  import Darwin
  import Foundation
#elseif canImport(Glibc)
  import Foundation
  import Glibc
#endif

foo()
bar()
baz()",
        );
    }

    #[test]
    fn conditional_imports_when_disabled() {
        let mut configuration = Configuration::default();
        configuration.ordered_imports.include_conditional_imports = false;
        assert_exact_formatting_with(
            &configuration,
            RULE,
            "import Zebras
import Apples
#if canImport(Darwin)
  import Foundation
  import Darwin
#elseif canImport(Glibc)
  import Glibc
  import Foundation
#endif
import Aardvarks

foo()
bar()
baz()",
            "import Aardvarks
import Apples
import Zebras

#if canImport(Darwin)
  import Foundation
  import Darwin
#elseif canImport(Glibc)
  import Glibc
  import Foundation
#endif

foo()
bar()
baz()",
        );
    }

    #[test]
    fn nested_conditional_imports() {
        let mut configuration = Configuration::default();
        configuration.ordered_imports.include_conditional_imports = true;
        assert_exact_formatting_with(
            &configuration,
            RULE,
            "import A
#if FOO
  import D
  #if BAR
    import F
    import E
  #else
    import H
    import G
  #endif
  import C
#endif
import B",
            "import A
import B

#if FOO
  import C
  import D

  #if BAR
    import E
    import F
  #else
    import G
    import H
  #endif
#endif",
        );
    }

    #[test]
    fn ignored_conditional_imports() {
        assert_exact_formatting(
            RULE,
            "import Zebras
import Apples
#if canImport(Darwin)
  import Darwin
#elseif canImport(Glibc)
  import Glibc
#endif
// swift-format-ignore
import Aardvarks

foo()
bar()
baz()",
            "import Apples
import Zebras

#if canImport(Darwin)
  import Darwin
#elseif canImport(Glibc)
  import Glibc
#endif
// swift-format-ignore
import Aardvarks

foo()
bar()
baz()",
        );
    }

    #[test]
    fn trailing_comments_on_top_level_code_items() {
        assert_exact_formatting(
            RULE,
            "import Zebras
import Apples
#if canImport(Darwin)
  import Darwin
#elseif canImport(Glibc)
  import Glibc
#endif  // canImport(Darwin)

foo()  // calls the foo
bar()  // calls the bar",
            "import Apples
import Zebras

#if canImport(Darwin)
  import Darwin
#elseif canImport(Glibc)
  import Glibc
#endif  // canImport(Darwin)

foo()  // calls the foo
bar()  // calls the bar",
        );
    }

    #[test]
    fn file_ignore_directive_only() {
        assert_exact_formatting(
            RULE,
            "// swift-format-ignore-file: DoNotUseSemicolons, FullyIndirectEnum
import Zoo
import Arrays

struct Foo {
  func foo() { bar();baz(); }
}",
            "// swift-format-ignore-file: DoNotUseSemicolons, FullyIndirectEnum

import Arrays
import Zoo

struct Foo {
  func foo() { bar();baz(); }
}",
        );
    }

    #[test]
    fn file_ignore_directive_with_already_sorted_imports() {
        assert_exact_formatting(
            RULE,
            "// swift-format-ignore-file: DoNotUseSemicolons, FullyIndirectEnum
import Arrays
import Zoo

struct Foo {
  func foo() { bar();baz(); }
}",
            "// swift-format-ignore-file: DoNotUseSemicolons, FullyIndirectEnum

import Arrays
import Zoo

struct Foo {
  func foo() { bar();baz(); }
}",
        );
    }

    #[test]
    fn file_ignore_directive_with_other_comments() {
        assert_exact_formatting(
            RULE,
            "// We need to ignore this file because it is generated
// swift-format-ignore-file: DoNotUseSemicolons, FullyIndirectEnum
// Line comment for Zoo
import Zoo
// Line comment for Array
import Arrays

struct Foo {
  func foo() { bar();baz(); }
}",
            "// We need to ignore this file because it is generated
// swift-format-ignore-file: DoNotUseSemicolons, FullyIndirectEnum

// Line comment for Array
import Arrays
// Line comment for Zoo
import Zoo

struct Foo {
  func foo() { bar();baz(); }
}",
        );
    }

    #[test]
    fn file_header_contains_file_ignore_directive() {
        assert_exact_formatting(
            RULE,
            "// This file has important contents.
// swift-format-ignore-file: DoNotUseSemicolons
// swift-format-ignore-file: FullyIndirectEnum
// Everything in this file is ignored.

import Zoo
import Arrays

struct Foo {
  func foo() { bar();baz(); }
}",
            "// This file has important contents.
// swift-format-ignore-file: DoNotUseSemicolons
// swift-format-ignore-file: FullyIndirectEnum
// Everything in this file is ignored.

import Arrays
import Zoo

struct Foo {
  func foo() { bar();baz(); }
}",
        );
    }

    #[test]
    fn preserves_empty_conditional_compilation_block() {
        let mut configuration = Configuration::default();
        configuration.ordered_imports.include_conditional_imports = true;
        assert_exact_formatting_with(
            &configuration,
            RULE,
            "import Apples
import Zebras

#if FOO
#endif

foo()",
            "import Apples
import Zebras

#if FOO
#endif

foo()",
        );
    }

    #[test]
    fn preserves_header_comment_in_conditional_compilation_block() {
        let mut configuration = Configuration::default();
        configuration.ordered_imports.include_conditional_imports = true;
        assert_exact_formatting_with(
            &configuration,
            RULE,
            "import Apples

#if FOO
  // Performing FOO-specific logic

  import Foundation
#endif

foo()",
            "import Apples

#if FOO
  // Performing FOO-specific logic

  import Foundation
#endif

foo()",
        );
    }

    #[test]
    fn preserves_comments_only_in_conditional_compilation_block() {
        let mut configuration = Configuration::default();
        configuration.ordered_imports.include_conditional_imports = true;
        assert_exact_formatting_with(
            &configuration,
            RULE,
            "import Apples

#if FOO
  // Just a comment
  // Another comment
#endif

foo()",
            "import Apples

#if FOO
  // Just a comment
  // Another comment
#endif

foo()",
        );
    }

    #[test]
    fn ordering_with_grouping_disabled() {
        let mut configuration = Configuration::default();
        configuration.ordered_imports.should_group_imports = false;
        assert_exact_formatting_with(
            &configuration,
            RULE,
            "import Core
@testable import func Darwin.C.isatty
import enum Darwin.D.isatty
import Foundation
@_implementationOnly import InternalModule
import MyModuleUnderTest
@testable import SwiftFormat
import SwiftSyntax
import UIKit

let a = 3",
            "import Core
@testable import func Darwin.C.isatty
import enum Darwin.D.isatty
import Foundation
@_implementationOnly import InternalModule
import MyModuleUnderTest
@testable import SwiftFormat
import SwiftSyntax
import UIKit

let a = 3",
        );
    }

    #[test]
    fn mixed_content_ordering_with_grouping_disabled() {
        let mut configuration = Configuration::default();
        configuration.ordered_imports.should_group_imports = false;
        assert_exact_formatting_with(
            &configuration,
            RULE,
            "// Header comment

import Core
let a = 3
@testable import func Darwin.C.isatty
// Third comment
import Foundation
let b = 4
// Second comment
import enum Darwin.D.isatty",
            "// Header comment

import Core
@testable import func Darwin.C.isatty
// Second comment
import enum Darwin.D.isatty
// Third comment
import Foundation

let a = 3
let b = 4",
        );
    }

    #[test]
    fn invalid_ordering_with_grouping_disabled() {
        let mut configuration = Configuration::default();
        configuration.ordered_imports.should_group_imports = false;
        assert_exact_formatting_with(
            &configuration,
            RULE,
            "import Core
import func Darwin.C.isatty
@testable import SwiftFormat
import enum Darwin.D.isatty
@_implementationOnly import InternalModule
@testable import MyModuleUnderTest
import SwiftSyntax
import Foundation
import UIKit

let a = 3",
            "import Core
import func Darwin.C.isatty
import enum Darwin.D.isatty
import Foundation
@_implementationOnly import InternalModule
@testable import MyModuleUnderTest
@testable import SwiftFormat
import SwiftSyntax
import UIKit

let a = 3",
        );
    }
}
