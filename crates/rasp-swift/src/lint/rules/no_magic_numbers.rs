use rustc_hash::FxHashSet;

use super::Rule;
use crate::lint::attributes::has_attribute;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ActorDeclSyntax, AttributeListSyntax, ClassDeclSyntax, EnumDeclSyntax, ExprSyntax,
    ExtensionDeclSyntax, FunctionCallExprSyntax, FunctionDeclSyntax, IdentifierTypeSyntax,
    IfConfigClauseSyntax, InfixOperatorExprSyntax, InheritanceClauseSyntax, LabeledExprSyntax,
    MacroExpansionExprSyntax, MemberBlockSyntax, PatternBindingSyntax, StructDeclSyntax, Syntax,
    SyntaxCollection, SyntaxKind, SyntaxVisitor, TokenKind, TokenSyntax, TupleExprSyntax,
    VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("no_magic_numbers", check).opt_in();

const REASON: &str = "Magic numbers should be replaced by named constants";
const TEST_PARENT_CLASSES: [&str; 2] = ["QuickSpec", "XCTestCase"];
const COLOR_LITERAL_COMPONENTS: [&str; 4] = ["alpha", "blue", "green", "red"];
const COLOR_COMPONENTS: [&str; 9] = [
    "alpha",
    "blue",
    "brightness",
    "displayP3Red",
    "green",
    "hue",
    "red",
    "saturation",
    "white",
];
const ALLOWED_NUMBERS: [f64; 3] = [0.0, 1.0, 100.0];

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let mut test_parents = options.strings("test_parent_classes").unwrap_or_default();
    test_parents.extend(TEST_PARENT_CLASSES.map(str::to_owned));
    let mut finder = Finder {
        file,
        test_classes: test_classes(file, &test_parents),
        test_parents,
        allowed: allowed_numbers(options),
        found: Vec::new(),
    };
    walk(&mut finder, file.folded_root());
    for position in finder.found {
        report.at(position, REASON);
    }
}

fn allowed_numbers(options: &Options) -> Vec<f64> {
    let configured = options.strings("allowed_numbers").unwrap_or_default();
    configured
        .iter()
        .filter_map(|text| text.parse().ok())
        .chain(ALLOWED_NUMBERS)
        .collect()
}

fn test_classes<'a>(file: &File<'a>, parents: &[String]) -> FxHashSet<&'a str> {
    file.nodes::<ClassDeclSyntax<'_>>()
        .filter(|class| inherits(class.inheritance_clause(), parents))
        .map(|class| class.name().text())
        .collect()
}

struct Finder<'f, 'a> {
    file: &'f File<'a>,
    test_classes: FxHashSet<&'a str>,
    test_parents: Vec<String>,
    allowed: Vec<f64>,
    found: Vec<usize>,
}

impl<'a> SyntaxVisitor<'a> for Finder<'_, 'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if is_compilation_condition(node) || self.is_exempt(node) {
            return VisitorContinueKind::SkipChildren;
        }
        if let Some(token) = node.as_::<TokenSyntax<'_>>() {
            self.check_token(token);
        }
        VisitorContinueKind::VisitChildren
    }
}

impl<'a> Finder<'_, 'a> {
    fn is_exempt(&self, node: Syntax<'a>) -> bool {
        match node.kind() {
            SyntaxKind::ClassDecl => node.as_().is_some_and(|class: ClassDeclSyntax<'_>| {
                inherits(class.inheritance_clause(), &self.test_parents)
                    || is_test_suite(class.attributes(), class.member_block())
            }),
            SyntaxKind::ActorDecl => node.as_().is_some_and(|actor: ActorDeclSyntax<'_>| {
                is_test_suite(actor.attributes(), actor.member_block())
            }),
            SyntaxKind::EnumDecl => node.as_().is_some_and(|declaration: EnumDeclSyntax<'_>| {
                is_test_suite(declaration.attributes(), declaration.member_block())
            }),
            SyntaxKind::StructDecl => {
                node.as_().is_some_and(|declaration: StructDeclSyntax<'_>| {
                    is_test_suite(declaration.attributes(), declaration.member_block())
                })
            }
            SyntaxKind::ExtensionDecl => {
                node.as_()
                    .is_some_and(|extension: ExtensionDeclSyntax<'_>| {
                        self.test_classes
                            .contains(self.file.text(*extension.extended_type()))
                    })
            }
            SyntaxKind::FunctionDecl => node.as_().is_some_and(is_test),
            SyntaxKind::MacroExpansionExpr => {
                node.as_()
                    .is_some_and(|expansion: MacroExpansionExprSyntax<'_>| {
                        expansion.macro_name().text() == "Preview"
                    })
            }
            SyntaxKind::PatternBinding => node.as_().is_some_and(is_simple_tuple),
            _ => false,
        }
    }

    fn check_token(&mut self, token: TokenSyntax<'a>) {
        if !matches!(
            token.token_kind(),
            TokenKind::FloatLiteral | TokenKind::IntegerLiteral
        ) {
            return;
        }
        let Some(literal) = token.parent().filter(|parent| {
            matches!(
                parent.kind(),
                SyntaxKind::FloatLiteralExpr | SyntaxKind::IntegerLiteralExpr
            )
        }) else {
            return;
        };
        if number(token.text()).is_some_and(|number| !self.allowed.contains(&number))
            && !self.is_named(literal)
            && !self.is_shifted(literal)
            && !self.is_color_component(literal)
        {
            self.found.push(token.start_position());
        }
    }

    fn is_named(&self, literal: Syntax<'a>) -> bool {
        let parent = literal.parent().and_then(|parent| {
            let passes_through = match parent.kind() {
                SyntaxKind::PostfixOperatorExpr | SyntaxKind::PrefixOperatorExpr => true,
                _ => self.has_operator(parent, ["...", "..<"]),
            };
            if passes_through {
                parent.parent()
            } else {
                Some(parent)
            }
        });
        parent.is_some_and(|parent| parent.kind() == SyntaxKind::InitializerClause)
    }

    fn is_shifted(&self, literal: Syntax<'a>) -> bool {
        literal.parent().is_some_and(|parent| {
            self.has_operator(parent, ["<<", ">>"])
                && parent
                    .parent()
                    .is_none_or(|outer| !outer.is::<ExprSyntax<'_>>())
        })
    }

    fn has_operator(&self, node: Syntax<'a>, operators: [&str; 2]) -> bool {
        node.as_::<InfixOperatorExprSyntax<'_>>()
            .is_some_and(|infix| operators.contains(&self.file.text(*infix.operator())))
    }

    fn is_color_component(&self, literal: Syntax<'a>) -> bool {
        let Some(argument) = literal.parent() else {
            return false;
        };
        let Some(owner) = argument.parent().and_then(Syntax::parent) else {
            return false;
        };
        let label = argument
            .as_::<LabeledExprSyntax<'_>>()
            .and_then(LabeledExprSyntax::label)
            .map_or("", TokenSyntax::text);
        if let Some(call) = owner.as_::<FunctionCallExprSyntax<'_>>() {
            return COLOR_COMPONENTS.contains(&label)
                && matches!(
                    self.file.text(*call.called_expression()),
                    "UIColor" | "UIColor.init"
                );
        }
        owner
            .as_::<MacroExpansionExprSyntax<'_>>()
            .is_some_and(|expansion| {
                expansion.macro_name().text() == "colorLiteral"
                    && COLOR_LITERAL_COMPONENTS.contains(&label)
            })
    }
}

fn is_compilation_condition(node: Syntax<'_>) -> bool {
    node.index_in_parent() == IfConfigClauseSyntax::CONDITION
        && node
            .parent()
            .is_some_and(|parent| parent.kind() == SyntaxKind::IfConfigClause)
}

fn inherits(clause: Option<InheritanceClauseSyntax<'_>>, parents: &[String]) -> bool {
    clause.is_some_and(|clause| {
        clause.inherited_types().iter().any(|inherited| {
            inherited
                .type_()
                .as_::<IdentifierTypeSyntax<'_>>()
                .is_some_and(|name| parents.iter().any(|parent| parent == name.name().text()))
        })
    })
}

fn is_test_suite(attributes: AttributeListSyntax<'_>, members: MemberBlockSyntax<'_>) -> bool {
    has_attribute(attributes, "Suite")
        || members
            .members()
            .iter()
            .any(|member| member.decl().as_().is_some_and(is_test))
}

fn is_test(function: FunctionDeclSyntax<'_>) -> bool {
    has_attribute(function.attributes(), "Test")
}

fn is_simple_tuple(binding: PatternBindingSyntax<'_>) -> bool {
    binding
        .initializer()
        .and_then(|initializer| initializer.value().as_::<TupleExprSyntax<'_>>())
        .is_some_and(|tuple| {
            tuple.elements().iter().all(|element| {
                matches!(
                    element.expression().kind(),
                    SyntaxKind::BooleanLiteralExpr
                        | SyntaxKind::FloatLiteralExpr
                        | SyntaxKind::IntegerLiteralExpr
                        | SyntaxKind::StringLiteralExpr
                )
            })
        })
}

fn number(text: &str) -> Option<f64> {
    let text = text.replace('_', "");
    match text.strip_prefix("0x") {
        Some(digits) => hexadecimal(digits),
        None => text.parse().ok(),
    }
}

fn hexadecimal(text: &str) -> Option<f64> {
    let (digits, exponent) = text.split_once(['p', 'P']).unwrap_or((text, "0"));
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let mut value = 0.0;
    for digit in whole.chars().chain(fraction.chars()) {
        value = value * 16.0 + f64::from(digit.to_digit(16)?);
    }
    let shift = i32::try_from(fraction.len()).ok()?.checked_mul(4)?;
    let exponent: i32 = exponent.parse().ok()?;
    let exponent = exponent.checked_sub(shift)?;
    let half = exponent / 2;
    Some(value * 2.0_f64.powi(half) * 2.0_f64.powi(exponent - half))
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn ignores_compilation_conditions() {
        assert_marked(
            "no_magic_numbers",
            "",
            "#if compiler(>=5.3)\nf(↓5.3)\n#endif",
        );
    }

    #[test]
    fn reads_very_small_hexadecimal_numbers() {
        assert_marked("no_magic_numbers", "", "f(↓0x1p-1074)\nf(0x0p5)\nf(0x64)");
    }

    #[test]
    fn extends_the_allowed_numbers() {
        assert_marked("no_magic_numbers", "{allowed_numbers: [7]}", "f(1, 7, ↓8)");
    }
}
