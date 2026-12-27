mod arrays;
mod assignments;
mod booleans;
mod constants;
mod declarations;
mod descendants;
mod distance;
mod equals_null;
mod exceptions;
mod finals;
mod guards;
mod hidden;
mod loops;
mod methods;
mod nesting;
mod numbers;
mod overloads;
mod parentheses;
mod patterns;
mod semicolons;
mod strings;
mod switches;
mod this;
mod types;
mod unnamed;
mod unused;

use super::super::super::blocks;
use super::super::super::tree::{Kind, Ref};
use super::super::options::Options;
use super::super::source::{Found, Source};
use super::super::{Build, Check};

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("AvoidInlineConditionals", nesting::inline_conditionals),
    ("NestedForDepth", nesting::nested_for_depth),
    ("NestedIfDepth", nesting::nested_if_depth),
    ("NestedTryDepth", nesting::nested_try_depth),
    ("ReturnCount", nesting::return_count),
    ("RequireThis", this::require_this),
    (
        "UnnecessarySemicolonAfterOuterTypeDeclaration",
        semicolons::after_outer_type,
    ),
    (
        "UnnecessarySemicolonAfterTypeMemberDeclaration",
        semicolons::after_member,
    ),
    (
        "UnnecessarySemicolonInEnumeration",
        semicolons::in_enumeration,
    ),
    (
        "UnnecessarySemicolonInTryWithResources",
        semicolons::in_resources,
    ),
    ("ArrayTrailingComma", arrays::array_trailing_comma),
    ("ArrayTypeStyle", declarations::array_type_style),
    ("CovariantEquals", methods::covariant_equals),
    ("VariableDeclarationUsageDistance", distance::usage_distance),
    ("DefaultComesLast", switches::default_comes_last),
    ("EmptyStatement", empty_statement),
    ("EqualsAvoidNull", equals_null::equals_avoid_null),
    ("EqualsHashCode", methods::equals_hash_code),
    ("ExplicitInitialization", numbers::explicit_initialization),
    ("FallThrough", switches::fall_through),
    ("FinalLocalVariable", finals::final_local_variable),
    ("HiddenField", hidden::hidden_field),
    ("IllegalCatch", exceptions::illegal_catch),
    ("IllegalInstantiation", declarations::illegal_instantiation),
    ("IllegalThrows", exceptions::illegal_throws),
    ("IllegalType", types::illegal_type),
    ("InnerAssignment", assignments::inner_assignment),
    ("MagicNumber", numbers::magic_number),
    ("MissingSwitchDefault", switches::missing_switch_default),
    (
        "MultipleVariableDeclarations",
        declarations::multiple_variables,
    ),
    ("MultipleStringLiterals", strings::multiple_string_literals),
    ("NoArrayTrailingComma", arrays::no_array_trailing_comma),
    ("NoClone", methods::no_clone),
    ("NoEnumTrailingComma", arrays::no_enum_trailing_comma),
    ("NoFinalizer", methods::no_finalizer),
    ("OneStatementPerLine", one_statement_per_line),
    (
        "SimplifyBooleanExpression",
        booleans::simplify_boolean_expression,
    ),
    ("SimplifyBooleanReturn", booleans::simplify_boolean_return),
    ("OverloadMethodsDeclarationOrder", overloads::overloads),
    ("ParameterAssignment", assignments::parameter_assignment),
    ("StringLiteralEquality", constants::string_literal_equality),
    ("SuperClone", methods::super_clone),
    ("SuperFinalize", methods::super_finalize),
    (
        "UnnecessaryParentheses",
        parentheses::unnecessary_parentheses,
    ),
    ("UnusedLocalVariable", unused::unused_local_variable),
    ("DescendantToken", descendants::descendant_token),
    ("FinalPatternVariable", patterns::final_pattern_variable),
    ("ModifiedControlVariable", loops::modified_control_variable),
    (
        "PatternVariableAssignment",
        patterns::pattern_variable_assignment,
    ),
    (
        "UnnecessaryNullCheckWithInstanceOf",
        guards::unnecessary_null_check,
    ),
    (
        "UnusedCatchParameterShouldBeUnnamed",
        unnamed::unused_catch_parameter,
    ),
    (
        "UnusedLambdaParameterShouldBeUnnamed",
        unnamed::unused_lambda_parameter,
    ),
    ("WhenShouldBeUsed", guards::when_should_be_used),
    ("UpperEll", upper_ell),
];

const TYPES: [Kind; 5] = [
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::AnnotationDef,
    Kind::RecordDef,
];

fn unwrapped(source: &Source<'_, '_>, at: Option<Ref>) -> Option<Ref> {
    std::iter::successors(at, |at| source.next(*at)).find(|at| source.kind(*at) != Kind::Lparen)
}

fn upper_ell(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for at in source.all(Kind::NumLong) {
            if source.text(at).ends_with('l') {
                found.node(source, at, "Write the suffix of a long number as `L`");
            }
        }
    })
}

fn empty_statement(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for at in source.tree.walk() {
            let is_empty = match source.kind(at) {
                Kind::EmptyStat => true,
                Kind::Semi => is_stray(source, at),
                _ => false,
            };
            if is_empty {
                found.node(source, at, "Remove this lone semicolon");
            }
        }
    })
}

fn is_stray(source: &Source<'_, '_>, semicolon: Ref) -> bool {
    let is_first_after_constants = |before: Option<Ref>| {
        before.is_some_and(|before| {
            matches!(
                source.kind(before),
                Kind::Lcurly | Kind::Comma | Kind::EnumConstantDef
            )
        })
    };
    match source.parent_kind(semicolon) {
        Some(Kind::CompilationUnit | Kind::CompactCompilationUnit) => true,
        Some(Kind::Objblock) => {
            let owner = source.parent(semicolon).and_then(|at| source.parent(at));
            !(source.is(owner, Kind::EnumDef)
                && is_first_after_constants(source.previous(semicolon)))
        }
        _ => false,
    }
}

fn one_statement_per_line(options: &mut Options<'_>) -> Check {
    let counts_resources = options.flag("treatTryResourcesAsStatement", false);
    Box::new(move |source, found| {
        found.append(|findings| {
            blocks::statements_per_line(source.file, false, findings);
        });
        if counts_resources {
            resources_per_line(source, found);
        }
    })
}

fn resources_per_line(source: &Source<'_, '_>, found: &mut Found<'_>) {
    for resources in source.all(Kind::Resources) {
        let mut previous = None;
        let mut is_declared = false;
        for resource in source.children(resources) {
            if source.kind(resource) != Kind::Resource {
                if is_declared {
                    previous = Some(source.line(resource));
                }
                continue;
            }
            is_declared = source.has(resource, Kind::Assign);
            let start = source.leftmost(resource);
            let line = source.file.line(start);
            if is_declared && previous == Some(line) {
                found.token(start, "Put each resource on its own line");
            }
        }
    }
}
