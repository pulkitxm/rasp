use super::Rule;
use crate::lint::attributes::has_attribute;
use crate::lint::declarations::{
    TypeDeclaration, is_type_member, is_type_modifier, members_with_conditional, type_declarations,
};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::ordering::{Ordered, configured_order, misplaced};
use crate::lint::report::Report;
use crate::syntax::{
    DeclModifierListSyntax, DeclSyntax, FunctionDeclSyntax, SyntaxCollection, SyntaxKind,
    VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("type_contents_order", check).opt_in();

const MODIFIERS: usize = 1;
const KEYWORD: usize = 2;
const VIEW_LIFE_CYCLE_METHODS: [&str; 11] = [
    "loadView",
    "loadViewIfNeeded",
    "viewDidAppear",
    "viewDidDisappear",
    "viewDidLayoutSubviews",
    "viewDidLoad",
    "viewIsAppearing",
    "viewWillAppear",
    "viewWillDisappear",
    "viewWillLayoutSubviews",
    "willMove",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TypeContent {
    Case,
    TypeAlias,
    AssociatedType,
    Subtype,
    TypeProperty,
    InstanceProperty,
    IbInspectable,
    IbOutlet,
    Initializer,
    TypeMethod,
    ViewLifeCycleMethod,
    IbAction,
    IbSegueAction,
    OtherMethod,
    Subscript,
    Deinitializer,
}

impl Ordered for TypeContent {
    const ALL: &'static [Self] = &[
        Self::Case,
        Self::TypeAlias,
        Self::AssociatedType,
        Self::Subtype,
        Self::TypeProperty,
        Self::InstanceProperty,
        Self::IbInspectable,
        Self::IbOutlet,
        Self::Initializer,
        Self::TypeMethod,
        Self::ViewLifeCycleMethod,
        Self::IbAction,
        Self::IbSegueAction,
        Self::OtherMethod,
        Self::Subscript,
        Self::Deinitializer,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Case => "case",
            Self::TypeAlias => "type_alias",
            Self::AssociatedType => "associated_type",
            Self::Subtype => "subtype",
            Self::TypeProperty => "type_property",
            Self::InstanceProperty => "instance_property",
            Self::IbInspectable => "ib_inspectable",
            Self::IbOutlet => "ib_outlet",
            Self::Initializer => "initializer",
            Self::TypeMethod => "type_method",
            Self::ViewLifeCycleMethod => "view_life_cycle_method",
            Self::IbAction => "ib_action",
            Self::IbSegueAction => "ib_segue_action",
            Self::OtherMethod => "other_method",
            Self::Subscript => "subscript",
            Self::Deinitializer => "deinitializer",
        }
    }
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let order = if options.get("order").is_some() {
        configured_order(options).unwrap_or_else(|| {
            report.severity = RULE.severity;
            default_order()
        })
    } else {
        default_order()
    };
    for declaration in type_declarations(file) {
        check_type(declaration, &order, report);
    }
}

fn default_order() -> Vec<Vec<TypeContent>> {
    let mut order: Vec<Vec<_>> = Vec::new();
    for content in TypeContent::ALL {
        match (content, order.last_mut()) {
            (TypeContent::AssociatedType | TypeContent::IbSegueAction, Some(group)) => {
                group.push(*content);
            }
            _ => order.push(vec![*content]),
        }
    }
    order
}

fn check_type(
    declaration: TypeDeclaration<'_>,
    order: &[Vec<TypeContent>],
    report: &mut Report<'_, '_>,
) {
    let (contents, positions): (Vec<_>, Vec<_>) = members_with_conditional(declaration.members)
        .into_iter()
        .filter_map(|member| {
            let content = content(member)?;
            Some((content, position(member, content)?))
        })
        .unzip();
    for misplaced in misplaced(&contents, order) {
        report.at(
            positions[misplaced.index],
            misplaced.reason("type content(s)"),
        );
    }
}

fn position(member: DeclSyntax<'_>, content: TypeContent) -> Option<usize> {
    let modifier = match content {
        TypeContent::TypeMethod | TypeContent::TypeProperty => member
            .child_as::<DeclModifierListSyntax<'_>>(MODIFIERS)?
            .iter()
            .find(|modifier| is_type_modifier(*modifier)),
        _ => None,
    };
    match modifier {
        Some(modifier) => Some(modifier.start_position()),
        None => Some(member.child(KEYWORD)?.start_position()),
    }
}

fn content(member: DeclSyntax<'_>) -> Option<TypeContent> {
    if let Some(variable) = member.as_::<VariableDeclSyntax<'_>>() {
        return Some(variable_content(variable));
    }
    if let Some(function) = member.as_::<FunctionDeclSyntax<'_>>() {
        return Some(function_content(function));
    }
    Some(match member.kind() {
        SyntaxKind::EnumCaseDecl => TypeContent::Case,
        SyntaxKind::TypeAliasDecl => TypeContent::TypeAlias,
        SyntaxKind::AssociatedTypeDecl => TypeContent::AssociatedType,
        SyntaxKind::ActorDecl
        | SyntaxKind::ClassDecl
        | SyntaxKind::EnumDecl
        | SyntaxKind::ExtensionDecl
        | SyntaxKind::ProtocolDecl
        | SyntaxKind::StructDecl => TypeContent::Subtype,
        SyntaxKind::InitializerDecl => TypeContent::Initializer,
        SyntaxKind::SubscriptDecl => TypeContent::Subscript,
        SyntaxKind::DeinitializerDecl => TypeContent::Deinitializer,
        _ => return None,
    })
}

fn variable_content(variable: VariableDeclSyntax<'_>) -> TypeContent {
    if is_type_member(variable.modifiers()) {
        TypeContent::TypeProperty
    } else if has_attribute(variable.attributes(), "IBOutlet") {
        TypeContent::IbOutlet
    } else if has_attribute(variable.attributes(), "IBInspectable") {
        TypeContent::IbInspectable
    } else {
        TypeContent::InstanceProperty
    }
}

fn function_content(function: FunctionDeclSyntax<'_>) -> TypeContent {
    if is_type_member(function.modifiers()) {
        TypeContent::TypeMethod
    } else if VIEW_LIFE_CYCLE_METHODS.contains(&function.name().text()) {
        TypeContent::ViewLifeCycleMethod
    } else if has_attribute(function.attributes(), "IBAction") {
        TypeContent::IbAction
    } else if has_attribute(function.attributes(), "IBSegueAction") {
        TypeContent::IbSegueAction
    } else {
        TypeContent::OtherMethod
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with};

    const RULE: &str = "type_contents_order";

    #[test]
    fn a_member_can_be_misplaced_among_several_contents() {
        let source = "class A { func a() {}; static func b() {}; let c = 1; func d() {} }\n";
        assert_eq!(positions(RULE, source), [(1, 11), (1, 24)]);
    }

    #[test]
    fn contents_outside_of_the_order_are_misplaced_too() {
        let source = "class A { let a = 1; init() {}; let b = 1 }\n";
        let options = "{order: [instance_property]}";
        assert_eq!(positions_with(RULE, options, source), [(1, 22)]);
        assert!(positions_with(RULE, "{order: []}", source).is_empty());
    }
}
