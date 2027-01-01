use biome_js_syntax::export_ext::{AnyJsExported, ExportedItem};
use biome_js_syntax::{
    AnyJsBinding, AnyJsExpression, AnyJsFormalParameter, AnyJsFunction, AnyJsParameter,
    JsArrowFunctionExpression, JsAssignmentExpression, JsCallArgumentList, JsCallArguments,
    JsCallExpression, JsClassDeclaration, JsClassExportDefaultDeclaration,
    JsExportDefaultExpressionClause, JsExtendsClause, JsFunctionDeclaration,
    JsFunctionExportDefaultDeclaration, JsFunctionExpression, JsInitializerClause, JsLanguage,
    JsMethodClassMember, JsMethodObjectMember, JsObjectBindingPattern, JsPropertyClassMember,
    JsPropertyObjectMember, JsSyntaxToken, JsVariableDeclarator,
};
use biome_rowan::{
    AstNode, AstSeparatedList, SyntaxNode, SyntaxResult, TextRange, declare_node_union,
};

// This module provides utilities for analyzing React components in JavaScript/JSX code.
// It is mainly useful for identifying React components, their names,
// and their kinds (function or class).
//
// Supported declarations:
//
// ```js
// const MyComponent = () => { ... }; // var declarator
// let MyComponent; MyComponent = () => { ... }; // assignment expression
// export const MyComponent = () => { ... }; // named export
// export default function MyComponent() { ... } // default function export
// export default class MyComponent extends React.Component { ... } // default class export
// export function MyComponent() { ... } // named function export
// const components = {
//     MyComponent: () => { ... }, // Component as object property
//     MyComponent() { ... }, // Component as object method
// };
// class Components {
//    MyComponent() { ... }, // Component as class method
//    MyComponent = () => { ... }, // Component as class field
// }
// ```
//
// Supported function component wrappers are `memo` and `forwardRef`.
//
// ```js
// const MyComponent = memo(() => { ... }); // memo wrapper
// const MyComponent = forwardRef((props, ref) => { ... }); // forwardRef wrapper
// const MyComponent = memo(forwardRef((props, ref) => { ... })); // nested wrappers
// ```
//
// Supported class components are those that extend `Component` or `PureComponent`.
//
// ```js
// class MyComponent extends Component { ... } // class component extending a component imported from React-like library
// class MyComponent extends PureComponent { ... } // class component extending a pure component imported from React-like library
// ```

/// Represents information about a React component.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ReactComponentInfo {
    /// Range of the component definition start token.
    /// This can be used for diagnostics in the absence of the names.
    pub(crate) start_range: TextRange,
    /// Name of the component.
    pub(crate) name: Option<JsSyntaxToken>,
    /// Name of the function/class expression. It is not exposed outside of that function/class,
    /// but can be used to name the component for the user in the absence of a name.
    pub(crate) name_hint: Option<JsSyntaxToken>,
    /// Kind of the component.
    pub(crate) kind: ReactComponentKind,
}

impl ReactComponentInfo {
    /// Returns the declaration highlight range.
    /// If name or name_hint is not present, it will return the start range.
    pub(crate) fn declaration_highlight_range(&self) -> TextRange {
        if let Some(name) = &self.name {
            name.text_trimmed_range()
        } else if let Some(name_hint) = &self.name_hint {
            name_hint.text_trimmed_range()
        } else {
            self.start_range
        }
    }

    fn from_any_function_or_method_declaration(
        function_declaration: &AnyJsFunctionOrMethodDeclaration,
    ) -> Option<Self> {
        let name = function_declaration.name()?;

        if !function_declaration.has_valid_react_component_params()? {
            return None;
        }

        if !is_react_component_name(name.text_trimmed()) {
            return None;
        }

        Some(Self {
            name: Some(name),
            name_hint: None,
            start_range: function_declaration.start_range(),
            kind: ReactComponentKind::Function(ReactFunctionComponentInfo {
                wrappers: Box::new([]),
                function: AnyJsFunction::cast_ref(function_declaration.syntax()),
            }),
        })
    }

    fn from_any_class_declaration(class_declaration: &AnyJsClassDeclaration) -> Option<Self> {
        let super_class =
            ReactSuperClass::from_extends_clause(&class_declaration.extends_clause()?)?;
        let name = class_declaration
            .id()?
            .as_js_identifier_binding()?
            .name_token()
            .ok();

        Some(Self {
            start_range: class_declaration.start_range(),
            name,
            name_hint: None,
            kind: ReactComponentKind::Class(ReactClassComponentInfo { super_class }),
        })
    }

    /// Creates a `ReactComponentInfo` from a declaration.
    /// Declarations can be:
    /// - Function declaration
    /// - Class declaration
    /// - Variable declarator
    /// - Assignment expression
    pub(crate) fn from_declaration(syntax: &SyntaxNode<JsLanguage>) -> Option<Self> {
        if let Some(function_or_method) = AnyJsFunctionOrMethodDeclaration::cast_ref(syntax) {
            return Self::from_any_function_or_method_declaration(&function_or_method);
        }
        if let Some(class_declaration) = AnyJsClassDeclaration::cast_ref(syntax) {
            return Self::from_any_class_declaration(&class_declaration);
        }
        if let Some(variable_declarator) = JsVariableDeclarator::cast_ref(syntax) {
            let name = variable_declarator
                .id()
                .ok()?
                .as_any_js_binding()?
                .as_js_identifier_binding()?
                .name_token()
                .ok()?;

            let mut result = Self::from_expression(
                variable_declarator
                    .initializer()?
                    .expression()
                    .ok()?
                    .syntax(),
            )?;
            if !is_react_component_name(name.text_trimmed()) {
                return None;
            }
            result.name = Some(name);
            return Some(result);
        }
        if let Some(assignment) = JsAssignmentExpression::cast_ref(syntax) {
            let name = assignment
                .left()
                .ok()?
                .as_any_js_assignment()?
                .as_js_identifier_assignment()?
                .name_token()
                .ok()?;

            if !is_react_component_name(name.text_trimmed()) {
                return None;
            }

            let mut result = Self::from_expression(assignment.right().ok()?.syntax())?;
            result.name = Some(name);
            return Some(result);
        }
        if let Some(property) = AnyJsProperty::cast_ref(syntax) {
            let name = property.name()?;
            if !is_react_component_name(name.text_trimmed()) {
                return None;
            }
            let mut result = Self::from_expression(property.value()?.syntax())?;
            result.name = Some(name);
            return Some(result);
        }
        if let Some(export_default) = JsExportDefaultExpressionClause::cast_ref(syntax)
            && let Some(result) = Self::from_expression(export_default.expression().ok()?.syntax())
        {
            if let ReactComponentKind::Function(function_info) = &result.kind {
                // If the function is not wrapped in memo or forwardRef and has no name,
                // we can't be sure that it's a React component.
                if function_info.wrappers.is_empty() {
                    return None;
                }
            }
            return Some(result);
        }
        None
    }

    /// Creates a `ReactComponentInfo` from an expression.
    /// It is not guaranteed that the expression is a React component,
    /// but if any requirements are not met, it will return `None`.
    /// Never returns a name, can only return a name hint.
    pub(crate) fn from_expression(syntax: &SyntaxNode<JsLanguage>) -> Option<Self> {
        let any_expression = AnyJsExpression::cast_ref(syntax)?;
        // Classes can be expressions too. Example:
        //     const MyComponent = class extends React.Component {};
        if let AnyJsExpression::JsClassExpression(class_expression) = &any_expression {
            let extends_clause = class_expression.extends_clause()?;
            let super_class = ReactSuperClass::from_extends_clause(&extends_clause)?;
            return Some(Self {
                name: None,
                name_hint: class_expression.id().and_then(|id| {
                    id.as_js_identifier_binding()
                        .and_then(|id_binding| id_binding.name_token().ok())
                }),
                start_range: class_expression.class_token().map_or_else(
                    |_| class_expression.range(),
                    |class_token| class_token.text_range(),
                ),
                kind: ReactComponentKind::Class(ReactClassComponentInfo { super_class }),
            });
        }

        // Trying to handle as a React function component.

        let mut expression = any_expression;
        let mut wrappers = Vec::<ReactFunctionComponentWrapper>::new();

        // Check if the expression is wrapped in memo or forwardRef.
        while let Some(ReactFunctionComponentWrapperInfo {
            wrapper,
            wrapped_expression,
        }) = ReactFunctionComponentWrapperInfo::from_expression(&expression)
        {
            wrappers.push(wrapper);

            // There can be multiple wrappers, e.g. memo(forwardRef(...)).
            expression = wrapped_expression;
        }

        let mut name_hint = None;

        let function_expression = AnyJsFunctionExpression::cast_ref(expression.syntax());

        if wrappers.is_empty() && function_expression.is_none() {
            // We have no evidence that this is React component.
            return None;
        }

        // If the expressionn is not wrapped in memo or forwardRef,
        // check if it's a function expression.
        if wrappers.is_empty() {
            let function_expression = function_expression?;
            // Unwrapped expressions keep the classic one-parameter limit.
            // `forwardRef((props, ref) => ...)` skips this check via wrappers.
            if function_expression.param_count()? > 1 {
                return None;
            }
            name_hint = function_expression.name();
        };

        if let Some(identifier) = expression.as_js_identifier_expression() {
            name_hint = identifier
                .name()
                .ok()
                .and_then(|name| name.value_token().ok());
        }

        Some(Self {
            name: None,
            name_hint,
            start_range: expression.syntax().first_token()?.text_range(),
            kind: ReactComponentKind::Function(ReactFunctionComponentInfo {
                wrappers: wrappers.into_boxed_slice(),
                function: AnyJsFunction::cast_ref(expression.syntax()),
            }),
        })
    }

    /// Creates a `ReactComponentInfo` from an exported item.
    pub(crate) fn from_exported_item(item: &ExportedItem) -> Option<Self> {
        let exported = item.exported.as_ref()?;
        match exported {
            AnyJsExported::AnyJsExpression(expression) => {
                let mut result = Self::from_expression(expression.syntax())?;
                if let Some(ident) = item.identifier.as_ref()
                    && let Some(name) = ident.name_token()
                {
                    if !is_react_component_name(name.text_trimmed()) {
                        return None;
                    }
                    result.name = Some(name);
                }
                Some(result)
            }
            AnyJsExported::JsFunctionDeclaration(decl) => {
                Self::from_any_function_or_method_declaration(
                    &AnyJsFunctionOrMethodDeclaration::JsFunctionDeclaration(decl.clone()),
                )
            }
            AnyJsExported::JsFunctionExportDefaultDeclaration(decl) => {
                Self::from_any_function_or_method_declaration(
                    &AnyJsFunctionOrMethodDeclaration::JsFunctionExportDefaultDeclaration(
                        decl.clone(),
                    ),
                )
            }
            AnyJsExported::JsClassExportDefaultDeclaration(decl) => {
                Self::from_any_class_declaration(
                    &AnyJsClassDeclaration::JsClassExportDefaultDeclaration(decl.clone()),
                )
            }
            AnyJsExported::JsClassDeclaration(decl) => Self::from_any_class_declaration(
                &AnyJsClassDeclaration::JsClassDeclaration(decl.clone()),
            ),
            _ => None,
        }
    }

    /// Creates a `ReactComponentInfo` from a function expression.
    /// This is used to process function declarations, methods and function expressions
    /// in order to identify React components.
    pub(crate) fn from_function(syntax: &SyntaxNode<JsLanguage>) -> Option<Self> {
        if let Some(function_expression) = AnyJsFunctionExpression::cast_ref(syntax) {
            let mut expression = function_expression.as_any_js_expression();
            let mut wrappers = Vec::<ReactFunctionComponentWrapper>::new();
            while let Some(call_args) = expression.parent::<JsCallArgumentList>() {
                let call_expression = call_args
                    .parent::<JsCallArguments>()?
                    .parent::<JsCallExpression>()?;
                expression = AnyJsExpression::JsCallExpression(call_expression);
                let wrapper_info = ReactFunctionComponentWrapperInfo::from_expression(&expression)?;
                wrappers.push(wrapper_info.wrapper);
            }
            let mut name = None;

            // Find related declaration to get the name.
            if let Some(init) = expression.parent::<JsInitializerClause>() {
                if let Some(variable_declarator) = init.parent::<JsVariableDeclarator>() {
                    name = variable_declarator
                        .id()
                        .ok()?
                        .as_any_js_binding()?
                        .as_js_identifier_binding()?
                        .name_token()
                        .ok();
                } else if let Some(property) = init.parent::<AnyJsProperty>() {
                    name = property.name();
                }
            } else if let Some(assignment) = expression.parent::<JsAssignmentExpression>() {
                name = assignment
                    .left()
                    .ok()?
                    .as_any_js_assignment()?
                    .as_js_identifier_assignment()?
                    .name_token()
                    .ok();
            } else if let Some(property) = expression.parent::<AnyJsProperty>() {
                name = property.name();
            }

            if let Some(name) = &name {
                if !is_react_component_name(name.text_trimmed()) {
                    return None;
                }
            } else if wrappers.is_empty() {
                // If we have no name and no wrappers,
                // we can't be sure that this is a React component.
                return None;
            }
            // We were collecting wrappers in reverse order.
            wrappers.reverse();
            Some(Self {
                name,
                name_hint: function_expression.name(),
                start_range: expression.syntax().first_token()?.text_range(),
                kind: ReactComponentKind::Function(ReactFunctionComponentInfo {
                    wrappers: wrappers.into_boxed_slice(),
                    function: AnyJsFunction::cast_ref(function_expression.syntax()),
                }),
            })
        } else if let Some(function_or_method) = AnyJsFunctionOrMethodDeclaration::cast_ref(syntax)
        {
            Self::from_any_function_or_method_declaration(&function_or_method)
        } else {
            None
        }
    }

    /// Returns the object binding pattern of the component's props parameter, if any.
    pub(crate) fn props_object_pattern(&self) -> Option<JsObjectBindingPattern> {
        let ReactComponentKind::Function(info) = &self.kind else {
            return None;
        };
        let parameters = info.function.as_ref()?.parenthesized_parameters()?;
        let first_parameter = parameters.items().into_iter().next()?.ok()?;
        first_parameter
            .as_any_js_formal_parameter()?
            .as_js_formal_parameter()?
            .binding()
            .ok()?
            .as_js_object_binding_pattern()
            .cloned()
    }
}

declare_node_union! {
    AnyJsClassDeclaration = JsClassExportDefaultDeclaration | JsClassDeclaration
}

impl AnyJsClassDeclaration {
    fn id(&self) -> Option<AnyJsBinding> {
        match self {
            Self::JsClassExportDefaultDeclaration(decl) => decl.id(),
            Self::JsClassDeclaration(decl) => decl.id().ok(),
        }
    }

    fn extends_clause(&self) -> Option<JsExtendsClause> {
        match self {
            Self::JsClassExportDefaultDeclaration(decl) => decl.extends_clause(),
            Self::JsClassDeclaration(decl) => decl.extends_clause(),
        }
    }

    fn start_range(&self) -> TextRange {
        (match self {
            Self::JsClassExportDefaultDeclaration(decl) => decl.class_token(),
            Self::JsClassDeclaration(decl) => decl.class_token(),
        })
        .map_or(self.range(), |token| token.text_range())
    }
}

declare_node_union! {
    AnyJsFunctionExpression = JsFunctionExpression | JsArrowFunctionExpression
}

/// Represents the kind of React component.
/// It can be either a function component or a class component.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ReactComponentKind {
    Function(ReactFunctionComponentInfo),
    Class(ReactClassComponentInfo),
}

impl AnyJsFunctionExpression {
    fn name(&self) -> Option<JsSyntaxToken> {
        match self {
            Self::JsFunctionExpression(expr) => {
                expr.id()?.as_js_identifier_binding()?.name_token().ok()
            }
            Self::JsArrowFunctionExpression(_) => None,
        }
    }

    fn param_count(&self) -> Option<usize> {
        match self {
            Self::JsFunctionExpression(expr) => Some(expr.parameters().ok()?.items().len()),
            Self::JsArrowFunctionExpression(expr) => {
                Some(expr.parameters().ok()?.as_js_parameters()?.items().len())
            }
        }
    }

    fn as_any_js_expression(&self) -> AnyJsExpression {
        match self {
            Self::JsFunctionExpression(expr) => AnyJsExpression::JsFunctionExpression(expr.clone()),
            Self::JsArrowFunctionExpression(expr) => {
                AnyJsExpression::JsArrowFunctionExpression(expr.clone())
            }
        }
    }
}

declare_node_union! {
    AnyJsFunctionOrMethodDeclaration =
        JsFunctionExportDefaultDeclaration
        | JsFunctionDeclaration
        | JsMethodClassMember
        | JsMethodObjectMember
}

impl AnyJsFunctionOrMethodDeclaration {
    fn name(&self) -> Option<JsSyntaxToken> {
        match self {
            Self::JsFunctionExportDefaultDeclaration(decl) => {
                decl.id()?.as_js_identifier_binding()?.name_token().ok()
            }
            Self::JsFunctionDeclaration(decl) => decl
                .id()
                .ok()?
                .as_js_identifier_binding()?
                .name_token()
                .ok(),
            Self::JsMethodClassMember(method) => method
                .name()
                .ok()?
                .as_js_literal_member_name()?
                .value()
                .ok(),
            Self::JsMethodObjectMember(method) => method
                .name()
                .ok()?
                .as_js_literal_member_name()?
                .value()
                .ok(),
        }
    }

    fn parameters(&self) -> Option<impl Iterator<Item = SyntaxResult<AnyJsParameter>>> {
        let parameters = match self {
            Self::JsFunctionExportDefaultDeclaration(decl) => decl.parameters(),
            Self::JsFunctionDeclaration(decl) => decl.parameters(),
            Self::JsMethodClassMember(method) => method.parameters(),
            Self::JsMethodObjectMember(method) => method.parameters(),
        };
        Some(parameters.ok()?.items().into_iter())
    }

    fn start_range(&self) -> TextRange {
        let function_token = match self {
            Self::JsFunctionDeclaration(decl) => decl.function_token().ok(),
            Self::JsFunctionExportDefaultDeclaration(decl) => decl.function_token().ok(),
            _ => None,
        };

        if let Some(token) = function_token {
            return token.text_range();
        }

        let name_range = match self {
            Self::JsMethodClassMember(method) => method.name().ok().map(|name| name.range()),
            Self::JsMethodObjectMember(method) => method.name().ok().map(|name| name.range()),
            _ => None,
        };

        if let Some(range) = name_range {
            return range;
        }

        self.range()
    }
}

declare_node_union! {
    AnyJsProperty = JsPropertyObjectMember | JsPropertyClassMember
}

impl AnyJsProperty {
    fn name(&self) -> Option<JsSyntaxToken> {
        match self {
            Self::JsPropertyObjectMember(property) => property
                .name()
                .ok()?
                .as_js_literal_member_name()?
                .value()
                .ok(),
            Self::JsPropertyClassMember(property) => property
                .name()
                .ok()?
                .as_js_literal_member_name()?
                .value()
                .ok(),
        }
    }

    fn value(&self) -> Option<AnyJsExpression> {
        match self {
            Self::JsPropertyObjectMember(property) => property.value().ok(),
            Self::JsPropertyClassMember(property) => property.value()?.expression().ok(),
        }
    }
}

/// Shared helpers for recognizing React function components.
trait ReactComponent {
    /// Whether this node's parameters are valid for a React function component.
    ///
    /// Function components may have zero or one parameter (`props`). Named
    /// declarations may also have a second `ref`-like parameter for components
    /// passed to `forwardRef()`, for example `forwardRef(MyComponent)`.
    fn has_valid_react_component_params(&self) -> Option<bool>;

    fn is_ref_parameter(parameter: &AnyJsParameter) -> bool {
        let name = match parameter {
            AnyJsParameter::AnyJsFormalParameter(AnyJsFormalParameter::JsFormalParameter(
                parameter,
            )) => parameter.binding().ok().and_then(|binding| {
                binding
                    .as_any_js_binding()?
                    .as_js_identifier_binding()?
                    .name_token()
                    .ok()
            }),
            AnyJsParameter::AnyJsFormalParameter(
                AnyJsFormalParameter::JsBogusParameter(_) | AnyJsFormalParameter::JsMetavariable(_),
            )
            | AnyJsParameter::JsRestParameter(_)
            | AnyJsParameter::TsThisParameter(_) => None,
        };

        name.is_some_and(|name| {
            let name = name.text_trimmed();
            name == "ref" || name.ends_with("Ref") || name.ends_with("ref")
        })
    }

    fn check_parameters(
        parameters: impl Iterator<Item = SyntaxResult<AnyJsParameter>>,
        allow_ref_parameter: bool,
    ) -> Option<bool> {
        let mut parameters = parameters;
        let first = parameters.next().transpose().ok()?;
        let second = parameters.next().transpose().ok()?;

        if parameters.next().is_some() {
            return Some(false);
        }

        Some(match (first, second) {
            (None | Some(_), None) => true,
            (Some(_), Some(second)) => allow_ref_parameter && Self::is_ref_parameter(&second),
            (None, Some(_)) => false,
        })
    }
}

impl ReactComponent for AnyJsFunctionOrMethodDeclaration {
    fn has_valid_react_component_params(&self) -> Option<bool> {
        // Only standalone function declarations can be passed to `forwardRef(...)`.
        // Class/object methods with a second ref-like param are not render functions.
        let allow_ref_parameter = matches!(
            self,
            Self::JsFunctionDeclaration(_) | Self::JsFunctionExportDefaultDeclaration(_)
        );
        Self::check_parameters(self.parameters()?, allow_ref_parameter)
    }
}

impl ReactComponent for ReactComponentInfo {
    fn has_valid_react_component_params(&self) -> Option<bool> {
        // Parameter shapes are validated while constructing the info.
        Some(true)
    }
}

/// Checks whether the given function name belongs to a React component, based
/// on the official convention for React component naming: React component names
/// must start with a capital letter.
pub(crate) fn is_react_component_name(name: &str) -> bool {
    name.chars().next().is_some_and(char::is_uppercase)
}

declare_node_union! {
    pub AnyPotentialReactComponentDeclaration =
        JsClassExportDefaultDeclaration
        | JsClassDeclaration
        | JsFunctionExportDefaultDeclaration
        | JsFunctionDeclaration
        | JsVariableDeclarator
        | JsAssignmentExpression
        | JsExportDefaultExpressionClause
        | JsMethodObjectMember
        | JsPropertyObjectMember
        | JsMethodClassMember
        | JsPropertyClassMember
}

/// Represents a React function component.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ReactFunctionComponentInfo {
    /// List of wrappers that was used to wrap the component.
    pub(crate) wrappers: Box<[ReactFunctionComponentWrapper]>,
    /// The function that implements the component, when it is a function or arrow.
    function: Option<AnyJsFunction>,
}

/// Represents a React class component.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ReactClassComponentInfo {
    /// Base class of the component.
    pub(crate) super_class: ReactSuperClass,
}

/// Represents the wrappers that can be used to wrap a React function component.
/// One component can be wrapped in multiple wrappers.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ReactFunctionComponentWrapper {
    /// Wrapped using `React.memo()`.
    Memo,
    /// Wrapped using `React.forwardRef()`.
    ForwardRef,
}

/// Wrapper (memo or forwardRef) with wrapped expression.
/// This is a utility struct to help with parsing and analyzing wrapped components.
struct ReactFunctionComponentWrapperInfo {
    wrapper: ReactFunctionComponentWrapper,
    wrapped_expression: AnyJsExpression,
}

impl ReactFunctionComponentWrapperInfo {
    fn from_expression(expression: &AnyJsExpression) -> Option<Self> {
        if let AnyJsExpression::JsCallExpression(call_expression) = &expression {
            let args = call_expression.arguments().ok()?.args();
            let callee_name = call_expression.callee().ok()?.get_callee_member_name()?;
            let callee_member_name = callee_name.text_trimmed();
            let args_len = args.len();
            if (callee_member_name == "memo" && !(1..=2).contains(&args_len))
                || (callee_member_name == "forwardRef" && args_len != 1)
            {
                return None;
            }
            let first_arg = args.first()?.ok()?;
            let wrapped_expression = first_arg.as_any_js_expression()?;
            if callee_member_name == "memo" {
                Some(Self {
                    wrapper: ReactFunctionComponentWrapper::Memo,
                    wrapped_expression: wrapped_expression.clone(),
                })
            } else if callee_member_name == "forwardRef" {
                Some(Self {
                    wrapper: ReactFunctionComponentWrapper::ForwardRef,
                    wrapped_expression: wrapped_expression.clone(),
                })
            } else {
                None
            }
        } else {
            None
        }
    }
}

/// Represents the super class of a React class component.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ReactSuperClass {
    Component,
    PureComponent,
}

impl ReactSuperClass {
    /// Checks if the given `extends_clause` is a React component class.
    /// This check isn't precise since it doesn't check that those components were
    /// actually imported from React/React-like library.
    /// This might be improved in the future if required.
    fn from_extends_clause(extends_clause: &JsExtendsClause) -> Option<Self> {
        let super_class = extends_clause.super_class().ok()?;
        let super_class_member = super_class.get_callee_member_name()?;
        let class_name = super_class_member.text_trimmed();
        if class_name == "Component" {
            Some(Self::Component)
        } else if class_name == "PureComponent" {
            Some(Self::PureComponent)
        } else {
            None
        }
    }
}
