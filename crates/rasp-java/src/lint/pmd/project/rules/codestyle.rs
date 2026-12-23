mod beans;
mod boxing;
mod branches;
mod casts;
mod classes;
mod comments;
mod diamonds;
mod fields;
mod finals;
mod imports;
mod inferred;
mod initializers;
mod interfaces;
mod linguistics;
mod literals;
mod methods;
mod modifiers;
mod moves;
mod sizes;
mod starts;

use super::super::super::File;
use super::super::super::codestyle;
use super::super::super::typing::is_annotated;
use super::super::Build;
use crate::ast::Id;
use crate::lint::checkstyle::project::Options;
use std::ops::RangeInclusive;

pub(super) const BUILDS: &[(&str, Build)] = &[
    ("AtLeastOneConstructor", classes::without_constructor),
    ("AvoidProtectedFieldInFinalClass", classes::protected_fields),
    (
        "AvoidProtectedMethodInFinalClassNotExtending",
        classes::protected_methods,
    ),
    ("AvoidUsingNativeCode", methods::native_libraries),
    ("BooleanGetMethodName", methods::boolean_getters),
    ("CallSuperInConstructor", classes::missing_super),
    ("ClassNamingConventions", codestyle::class_names),
    ("CommentDefaultAccessModifier", comments::default_access),
    ("ConfusingTernary", branches::confusing),
    ("ControlStatementBraces", codestyle::braces_required),
    ("CStyleArrayDeclaration", initializers::trailing_dimensions),
    ("EmptyControlStatement", codestyle::empty_bodies),
    (
        "EmptyMethodInAbstractClassShouldBeAbstract",
        methods::empty_in_abstract_class,
    ),
    (
        "FieldDeclarationsShouldBeAtStartOfClass",
        classes::late_fields,
    ),
    ("FieldNamingConventions", fields::names),
    (
        "FormalParameterNamingConventions",
        codestyle::parameter_names,
    ),
    ("GenericsNaming", sizes::generics),
    (
        "LambdaCanBeMethodReference",
        codestyle::reference_candidates,
    ),
    ("LinguisticNaming", linguistics::names),
    ("LocalHomeNamingConvention", beans::local_home),
    ("LocalInterfaceSessionNamingConvention", beans::local),
    ("LocalVariableCouldBeFinal", finals::locals),
    (
        "LocalVariableDeclarationShouldBeAtStartOfBlock",
        starts::declarations,
    ),
    ("LocalVariableNamingConventions", codestyle::local_names),
    ("LongVariable", sizes::long_variables),
    ("MDBAndSessionBeanNamingConvention", beans::beans),
    ("MethodArgumentCouldBeFinal", finals::parameters),
    ("MethodNamingConventions", codestyle::method_names),
    ("ModifierOrder", modifiers::order),
    ("OnlyOneReturn", methods::several_returns),
    ("PrematureDeclaration", moves::premature),
    ("RemoteInterfaceNamingConvention", beans::remote),
    ("RemoteSessionInterfaceNamingConvention", beans::remote_home),
    ("ShortClassName", sizes::short_classes),
    ("ShortMethodName", sizes::short_methods),
    ("ShortVariable", sizes::short_variables),
    ("TooManyStaticImports", imports::too_many_static),
    (
        "TypeParameterNamingConventions",
        codestyle::type_parameter_names,
    ),
    (
        "UnnecessaryAnnotationValueElement",
        codestyle::annotation_values,
    ),
    ("UnnecessaryBlock", branches::unnecessary_blocks),
    ("UnnecessaryBoxing", boxing::conversions),
    ("UnnecessaryCast", casts::unnecessary),
    (
        "UnnecessaryFullyQualifiedName",
        codestyle::unnecessary_qualifiers,
    ),
    ("UnnecessaryInterfaceDeclaration", interfaces::repeated),
    (
        "UnnecessaryLocalBeforeReturn",
        codestyle::returned_variables,
    ),
    ("UseDiamondOperator", diamonds::missing),
    ("UseExplicitTypes", inferred::hidden_types),
    ("UselessParentheses", codestyle::useless_parentheses),
    ("UseShortArrayInitializer", initializers::long_arrays),
    ("UseUnderscoresInNumericLiterals", literals::underscores),
    ("VariableCanBeInlined", codestyle::inlined_variables),
    ("VariableDeclarationUsageDistance", moves::distant),
];

fn list(options: &mut Options<'_>, name: &'static str, default: &'static str) -> Vec<String> {
    let text = options.text(name, default);
    let mut items: Vec<String> = text.split(',').map(|item| item.trim().to_owned()).collect();
    if items.last().is_some_and(String::is_empty) {
        drop(items.pop());
    }
    if text.contains('\\') || items.iter().any(String::is_empty) {
        options.refuse(name);
    }
    items
}

fn number(
    options: &mut Options<'_>,
    name: &'static str,
    default: usize,
    range: RangeInclusive<usize>,
) -> usize {
    let value = options.number(name, default);
    if !range.contains(&value) {
        options.refuse(name);
    }
    value
}

fn has_any(file: &File<'_>, owner: Id, annotations: &[String]) -> bool {
    let names: Vec<&str> = annotations.iter().map(String::as_str).collect();
    is_annotated(file, owner, &names)
}
