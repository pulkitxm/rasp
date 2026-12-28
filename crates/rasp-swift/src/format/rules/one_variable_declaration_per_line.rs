use super::{FormatRule, Promise};
use crate::format::context::Context;
use crate::format::convenience::without_comments;
use crate::syntax::{
    CodeBlockItemListSyntax, CodeBlockItemSyntax, Kinds, PatternBindingSyntax, Raw, Syntax,
    SyntaxCollection, SyntaxKind, SyntaxNode, SyntaxRewriter, Trivia, TriviaPiece,
    TypeAnnotationSyntax, VariableDeclSyntax,
};

#[derive(Debug)]
pub struct OneVariableDeclarationPerLine<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for OneVariableDeclarationPerLine<'a> {
    const NAME: &'static str = "OneVariableDeclarationPerLine";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::VariableDecl]);
    const PROMISE: Promise = Promise::CopiedWords(&[","]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let Some(items) = node.as_::<CodeBlockItemListSyntax<'a>>() else {
            return self.visit_children(node);
        };
        if !items
            .iter()
            .any(|item| multiple_variable_bindings(item).is_some())
        {
            return self.visit_children(node);
        }
        let mut new_items = Vec::new();
        for item in items.iter() {
            let Some(var_decl) = multiple_variable_bindings(item) else {
                new_items.push(Some(self.visit_children(item.syntax()).raw()));
                continue;
            };
            let visited = self.visit_children(var_decl.syntax());
            let Some(visited) = visited.as_::<VariableDeclSyntax<'a>>() else {
                let new_item = item.with(CodeBlockItemSyntax::ITEM, Some(visited));
                new_items.push(Some(new_item.raw()));
                continue;
            };
            new_items.extend(VariableDeclSplitter::new(visited).nodes_by_splitting(visited));
        }
        let arena = self.context.arena;
        arena.root(arena.raw_layout(SyntaxKind::CodeBlockItemList, &new_items))
    }
}

fn multiple_variable_bindings(item: CodeBlockItemSyntax<'_>) -> Option<VariableDeclSyntax<'_>> {
    item.item()
        .as_::<VariableDeclSyntax<'_>>()
        .filter(|var_decl| var_decl.bindings().len() > 1)
}

struct VariableDeclSplitter<'a> {
    var_decl: Syntax<'a>,
    binding_queue: Vec<(Syntax<'a>, Trivia<'a>)>,
    nodes: Vec<Option<Raw<'a>>>,
    fixed_up_trivia: bool,
}

impl<'a> VariableDeclSplitter<'a> {
    fn new(var_decl: VariableDeclSyntax<'a>) -> Self {
        Self {
            var_decl: var_decl.syntax(),
            binding_queue: Vec::new(),
            nodes: Vec::new(),
            fixed_up_trivia: false,
        }
    }

    fn nodes_by_splitting(mut self, var_decl: VariableDeclSyntax<'a>) -> Vec<Option<Raw<'a>>> {
        let mut preceding_trivia = var_decl.binding_specifier().trailing_trivia();
        for binding in var_decl.bindings().iter() {
            if binding.initializer().is_some() {
                let new_binding = binding.with(PatternBindingSyntax::TRAILING_COMMA, None);
                self.binding_queue.push((new_binding, preceding_trivia));
                self.flush_remaining();
            } else {
                self.binding_queue
                    .push((binding.syntax(), preceding_trivia));
                if let Some(type_annotation) = binding.type_annotation() {
                    self.flush_individually(type_annotation);
                }
            }
            preceding_trivia = binding
                .trailing_comma()
                .map_or(&[], |comma| comma.trailing_trivia());
        }
        self.flush_remaining();
        self.nodes
    }

    fn fix_original_var_decl_trivia(&mut self) {
        if !self.fixed_up_trivia {
            let copied = without_comments(self.var_decl);
            self.var_decl = copied.with_leading_trivia(&[TriviaPiece::Newlines(1)]);
            self.fixed_up_trivia = true;
        }
    }

    fn generate(&mut self, decl: Syntax<'a>, bindings: &[Option<Raw<'a>>]) {
        let arena = decl.arena();
        let bindings = arena.root(arena.raw_layout(SyntaxKind::PatternBindingList, bindings));
        let decl = decl.with(VariableDeclSyntax::BINDINGS, Some(bindings));
        let item = arena.raw_layout(SyntaxKind::CodeBlockItem, &[Some(decl.raw()), None]);
        self.nodes.push(Some(item));
        self.fix_original_var_decl_trivia();
    }

    fn flush_remaining(&mut self) {
        if self.binding_queue.is_empty() {
            return;
        }
        let bindings: Vec<_> = std::mem::take(&mut self.binding_queue)
            .into_iter()
            .map(|(binding, _)| Some(binding.raw()))
            .collect();
        self.generate(self.var_decl, &bindings);
    }

    fn flush_individually(&mut self, type_annotation: TypeAnnotationSyntax<'a>) {
        let mut type_annotation = type_annotation.syntax();
        for (binding, trailing_trivia) in std::mem::take(&mut self.binding_queue) {
            let new_binding = binding
                .with(PatternBindingSyntax::TYPE_ANNOTATION, Some(type_annotation))
                .with(PatternBindingSyntax::TRAILING_COMMA, None);
            let new_decl = with_specifier_trailing_trivia(self.var_decl, trailing_trivia);
            self.generate(new_decl, &[Some(new_binding.raw())]);
            type_annotation = without_comments(type_annotation);
        }
    }
}

fn with_specifier_trailing_trivia<'a>(var_decl: Syntax<'a>, trivia: Trivia<'a>) -> Syntax<'a> {
    let specifier = var_decl
        .child(VariableDeclSyntax::BINDING_SPECIFIER)
        .map(|specifier| specifier.with_trailing_trivia(trivia));
    var_decl.with(VariableDeclSyntax::BINDING_SPECIFIER, specifier)
}

#[cfg(test)]
mod tests {
    use super::OneVariableDeclarationPerLine;
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_exact_formatting;

    const RULE: &str = OneVariableDeclarationPerLine::NAME;

    #[test]
    fn multiple_variable_bindings() {
        assert_exact_formatting(
            RULE,
            r#"var a = 0, b = 2, (c, d) = (0, "h")
let e = 0, f = 2, (g, h) = (0, "h")
var x: Int { return 3 }
let a, b, c: Int
var j: Int, k: String, l: Float"#,
            r#"var a = 0
var b = 2
var (c, d) = (0, "h")
let e = 0
let f = 2
let (g, h) = (0, "h")
var x: Int { return 3 }
let a: Int
let b: Int
let c: Int
var j: Int
var k: String
var l: Float"#,
        );
    }

    #[test]
    fn nested_variable_bindings() {
        assert_exact_formatting(
            RULE,
            r#"var x: Int = {
  let y = 5, z = 10
  return z
}()

func foo() {
  let x = 4, y = 10
}

var x: Int {
  let y = 5, z = 10
  return z
}

var a: String = "foo" {
  didSet {
    let b, c: Bool
  }
}

let
  a: Int = {
    let p = 10, q = 20
    return p * q
  }(),
  b: Int = {
    var s: Int, t: Double
    return 20
  }()"#,
            r#"var x: Int = {
  let y = 5
let z = 10
  return z
}()

func foo() {
  let x = 4
let y = 10
}

var x: Int {
  let y = 5
let z = 10
  return z
}

var a: String = "foo" {
  didSet {
    let b: Bool
let c: Bool
  }
}

let
  a: Int = {
    let p = 10
let q = 20
    return p * q
  }()
let
  b: Int = {
    var s: Int
var t: Double
    return 20
  }()"#,
        );
    }

    #[test]
    fn mixed_initialized_and_typed_bindings() {
        assert_exact_formatting(
            RULE,
            r#"var a = 5, b: String
let c: Int, d = "d", e = "e", f: Double"#,
            r#"var a = 5
var b: String
let c: Int
let d = "d"
let e = "e"
let f: Double"#,
        );
    }

    #[test]
    fn comment_preceding_decl_is_not_repeated() {
        assert_exact_formatting(
            RULE,
            "// Comment
let a, b, c: Int",
            "// Comment
let a: Int
let b: Int
let c: Int",
        );
    }

    #[test]
    fn comments_preceding_bindings_are_kept() {
        assert_exact_formatting(
            RULE,
            "let /* a */ a, /* b */ b, /* c */ c: Int",
            "let /* a */ a: Int
let /* b */ b: Int
let /* c */ c: Int",
        );
    }

    #[test]
    fn comments_between_the_shared_words_are_not_repeated() {
        assert_exact_formatting(
            RULE,
            "@x /* why */ private /* so */ var /* sides */ a = 1, b = 2
let // sides
  c = 1, d = 2
var e, f: /* q */ A</* r */ Int>",
            "@x /* why */ private /* so */ var /* sides */ a = 1
@x  private  var  b = 2
let // sides
  c = 1
let d = 2
var e: /* q */ A</* r */ Int>
var f:  A< Int>",
        );
    }

    #[test]
    fn invalid_bindings_are_not_destroyed() {
        assert_exact_formatting(
            RULE,
            "let a, b, c = 5
let d, e
let f, g, h: Int = 5
let a: Int, b, c = 5, d, e: Int",
            "let a, b, c = 5
let d, e
let f, g, h: Int = 5
let a: Int
let b, c = 5
let d: Int
let e: Int",
        );
    }

    #[test]
    fn multiple_bindings_with_accessors_are_corrected() {
        assert_exact_formatting(
            RULE,
            r#"var x: Int { return 10 }, y = "foo" { didSet { print("changed") } }"#,
            r#"var x: Int { return 10 }
var y = "foo" { didSet { print("changed") } }"#,
        );
    }
}
