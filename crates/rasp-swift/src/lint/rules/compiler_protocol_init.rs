use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, ExprSyntax, FunctionCallExprSyntax, MemberAccessExprSyntax,
    SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("compiler_protocol_init", check);

struct LiteralProtocol {
    name: &'static str,
    labels: &'static [&'static str],
    types: &'static [&'static str],
}

const PROTOCOLS: &[LiteralProtocol] = &[
    LiteralProtocol {
        name: "ExpressibleByArrayLiteral",
        labels: &["arrayLiteral"],
        types: &[
            "Array",
            "ArraySlice",
            "ContiguousArray",
            "IndexPath",
            "IndexSet",
            "NSArray",
            "NSCountedSet",
            "NSMutableArray",
            "NSMutableOrderedSet",
            "NSMutableSet",
            "NSOrderedSet",
            "NSSet",
            "SBElementArray",
            "Set",
        ],
    },
    LiteralProtocol {
        name: "ExpressibleByNilLiteral",
        labels: &["nilLiteral"],
        types: &["Optional"],
    },
    LiteralProtocol {
        name: "ExpressibleByBooleanLiteral",
        labels: &["booleanLiteral"],
        types: &["Bool", "NSDecimalNumber", "NSNumber", "ObjCBool"],
    },
    LiteralProtocol {
        name: "ExpressibleByFloatLiteral",
        labels: &["floatLiteral"],
        types: &["Decimal", "NSDecimalNumber", "NSNumber"],
    },
    LiteralProtocol {
        name: "ExpressibleByIntegerLiteral",
        labels: &["integerLiteral"],
        types: &[
            "Decimal",
            "Double",
            "Float",
            "Float80",
            "NSDecimalNumber",
            "NSNumber",
        ],
    },
    LiteralProtocol {
        name: "ExpressibleByUnicodeScalarLiteral",
        labels: &["unicodeScalarLiteral"],
        types: &["StaticString", "String", "UnicodeScalar"],
    },
    LiteralProtocol {
        name: "ExpressibleByExtendedGraphemeClusterLiteral",
        labels: &["extendedGraphemeClusterLiteral"],
        types: &["Character", "StaticString", "String"],
    },
    LiteralProtocol {
        name: "ExpressibleByStringLiteral",
        labels: &["stringLiteral"],
        types: &[
            "CSLocalizedString",
            "NSMutableString",
            "NSString",
            "Selector",
            "StaticString",
            "String",
        ],
    },
    LiteralProtocol {
        name: "ExpressibleByStringInterpolation",
        labels: &["stringInterpolation", "stringInterpolationSegment"],
        types: &["String"],
    },
    LiteralProtocol {
        name: "ExpressibleByDictionaryLiteral",
        labels: &["dictionaryLiteral"],
        types: &[
            "Dictionary",
            "DictionaryLiteral",
            "NSDictionary",
            "NSMutableDictionary",
        ],
    },
];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if let Some(protocol) = called_protocol(call) {
            report.at(
                call.start_position(),
                format!(
                    "Initializers declared in compiler protocol {} shouldn't be called directly",
                    protocol.name
                ),
            );
        }
    }
}

fn called_protocol(call: FunctionCallExprSyntax<'_>) -> Option<&'static LiteralProtocol> {
    if call.trailing_closure().is_some() {
        return None;
    }
    let label = only_label(call)?;
    let protocol = PROTOCOLS
        .iter()
        .find(|protocol| protocol.labels.contains(&label))?;
    let name = initialized_type(call.called_expression())?;
    protocol.types.contains(&name).then_some(protocol)
}

fn only_label(call: FunctionCallExprSyntax<'_>) -> Option<&str> {
    let mut labels = call
        .arguments()
        .iter()
        .filter_map(|argument| Some(argument.label()?.text()));
    let label = labels.next()?;
    labels.next().is_none().then_some(label)
}

fn initialized_type(called: ExprSyntax<'_>) -> Option<&str> {
    let Some(member) = called.as_::<MemberAccessExprSyntax<'_>>() else {
        return name(called);
    };
    if member.decl_name().base_name().text() == "init" {
        name(member.base()?)
    } else {
        None
    }
}

fn name(expression: ExprSyntax<'_>) -> Option<&str> {
    let name = expression.as_::<DeclReferenceExprSyntax<'_>>()?;
    Some(name.base_name().text())
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::{assert_marked, violations};

    const RULE: &str = "compiler_protocol_init";

    #[test]
    fn only_types_with_literals_are_found() {
        assert_marked(
            RULE,
            "",
            "↓Array(arrayLiteral: ↓Set.init(arrayLiteral: 1), 2)",
        );
        assert_marked(RULE, "", "OptionSet(arrayLiteral: 1)");
        assert_marked(RULE, "", "Set<Int>(arrayLiteral: 1)");
    }

    #[test]
    fn other_labels_and_closures_make_it_another_initializer() {
        assert_marked(RULE, "", "Set(arrayLiteral: 1, count: 2)");
        assert_marked(RULE, "", "Set(arrayLiteral: 1) { 2 }");
    }

    #[test]
    fn both_labels_of_interpolations_name_the_same_protocol() {
        for label in ["stringInterpolation", "stringInterpolationSegment"] {
            let found = violations(RULE, "", &format!("String({label}: a)"));
            assert_eq!(
                found[0].reason,
                "Initializers declared in compiler protocol ExpressibleByStringInterpolation shouldn't be called directly"
            );
        }
    }
}
