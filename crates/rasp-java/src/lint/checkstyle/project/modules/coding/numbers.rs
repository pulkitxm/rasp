use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::{Kinds, Options};
use super::super::super::source::Source;

const TYPES_AND_VALUES: [Kind; 7] = [
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::RecordDef,
    Kind::AnnotationDef,
    Kind::LiteralNew,
    Kind::EnumConstantDef,
];

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
struct Numbers {
    kinds: Kinds,
    ignored: Vec<f64>,
    allowed: Kinds,
    ignores_hash_codes: bool,
    ignores_annotations: bool,
    ignores_fields: bool,
    ignores_defaults: bool,
}

pub(super) fn magic_number(options: &mut Options<'_>) -> Check {
    let words = options.words("ignoreNumbers", "-1, 0, 1, 2");
    let ignored: Option<Vec<f64>> = words.iter().map(|word| word.parse().ok()).collect();
    if ignored.is_none() {
        options.refuse("ignoreNumbers");
    }
    let rule = Numbers {
        kinds: options.tokens(
            &[Kind::NumDouble, Kind::NumFloat, Kind::NumInt, Kind::NumLong],
            &[],
        ),
        ignored: ignored.unwrap_or_default(),
        allowed: options.any_kinds(
            "constantWaiverParentToken",
            "ARRAY_INIT,ASSIGN,BAND,BNOT,BOR,BSR,BXOR,COLON,DIV,ELIST,EQUAL,EXPR,GE,GT,LE,\
             LITERAL_NEW,LT,METHOD_CALL,MINUS,MOD,NOT_EQUAL,PLUS,QUESTION,SL,SR,STAR,TYPECAST,\
             UNARY_MINUS,UNARY_PLUS",
        ),
        ignores_hash_codes: options.flag("ignoreHashCodeMethod", false),
        ignores_annotations: options.flag("ignoreAnnotation", false),
        ignores_fields: options.flag("ignoreFieldDeclaration", false),
        ignores_defaults: options.flag("ignoreAnnotationElementDefaults", true),
    };
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if rule.kinds.has(source.kind(at)) && rule.is_magic(source, at) {
                let sign = sign(source, at).unwrap_or(at);
                found.node(source, sign, "Give this number a name");
            }
        }
    })
}

impl Numbers {
    fn is_magic(&self, source: &Source<'_, '_>, at: Ref) -> bool {
        let Some(value) = value(source.text(at)) else {
            return false;
        };
        let is_negative = source.is(source.parent(at), Kind::UnaryMinus);
        let value = if is_negative { -value } else { value };
        !self.is_ignored(value) && !self.is_exempt(source, at) && !self.is_named(source, at)
    }

    fn is_ignored(&self, value: f64) -> bool {
        self.ignored
            .iter()
            .any(|ignored| ignored.to_bits() == value.to_bits())
    }

    fn is_exempt(&self, source: &Source<'_, '_>, at: Ref) -> bool {
        let is_below = |kind: Kind| source.above(at, &[kind]).is_some();
        (self.ignores_defaults && is_below(Kind::LiteralDefault) && in_element(source, at))
            || (self.ignores_annotations && is_below(Kind::Annotation))
            || (self.ignores_hash_codes && in_hash_code(source, at))
            || (self.ignores_fields && in_field(source, at))
    }

    fn is_named(&self, source: &Source<'_, '_>, at: Ref) -> bool {
        for above in source.tree.ancestors(at) {
            match source.kind(above) {
                Kind::EnumConstantDef => return true,
                Kind::VariableDef => return is_constant(source, above),
                kind if self.allowed.has(kind) => {}
                _ => return false,
            }
        }
        false
    }
}

fn sign(source: &Source<'_, '_>, at: Ref) -> Option<Ref> {
    source
        .parent(at)
        .filter(|sign| matches!(source.kind(*sign), Kind::UnaryMinus | Kind::UnaryPlus))
}

fn is_constant(source: &Source<'_, '_>, variable: Ref) -> bool {
    let owner = source.above(variable, &TYPES_AND_VALUES);
    source.has_modifier(variable, Kind::Final)
        || source.is(owner, Kind::InterfaceDef)
        || source.is(owner, Kind::AnnotationDef)
}

fn in_element(source: &Source<'_, '_>, at: Ref) -> bool {
    let default = source.above(at, &[Kind::LiteralDefault]);
    let element = default.and_then(|default| source.parent(default));
    source.is(element, Kind::AnnotationFieldDef)
}

fn in_hash_code(source: &Source<'_, '_>, at: Ref) -> bool {
    source.above(at, &[Kind::MethodDef]).is_some_and(|method| {
        let parameters = source.child(method, Kind::Parameters);
        source.name(method) == "hashCode"
            && !parameters.is_some_and(|all| source.has(all, Kind::ParameterDef))
    })
}

fn in_field(source: &Source<'_, '_>, at: Ref) -> bool {
    let field = source.above(at, &[Kind::VariableDef, Kind::Objblock]);
    let body = field
        .filter(|field| source.kind(*field) == Kind::VariableDef)
        .and_then(|field| source.parent(field))
        .filter(|body| source.kind(*body) == Kind::Objblock);
    let owner = body.and_then(|body| source.parent(body));
    owner.is_some_and(|owner| {
        matches!(
            source.kind(owner),
            Kind::ClassDef | Kind::RecordDef | Kind::LiteralNew
        )
    })
}

#[expect(
    clippy::cast_precision_loss,
    reason = "the official tool computes in the same floating type"
)]
fn value(text: &str) -> Option<f64> {
    let text = text.replace('_', "").to_ascii_lowercase();
    let (digits, radix) = if let Some(digits) = text.strip_prefix("0x") {
        if digits.contains('p') {
            return hexadecimal_float(digits);
        }
        (digits, 16)
    } else if let Some(digits) = text.strip_prefix("0b") {
        (digits, 2)
    } else if text.contains(['.', 'e', 'f', 'd']) {
        return text.trim_end_matches(['f', 'd']).parse().ok();
    } else if text.len() > 1 && text.starts_with('0') {
        (text.strip_prefix('0').unwrap_or(&text), 8)
    } else {
        (text.as_str(), 10)
    };
    if let Some(digits) = digits.strip_suffix('l') {
        let digits = if digits.is_empty() { "0" } else { digits };
        let value = u64::from_str_radix(digits, radix).ok()?;
        return Some(value.cast_signed() as f64);
    }
    let value = u32::from_str_radix(digits, radix).ok()?;
    Some(f64::from(value.cast_signed()))
}

#[expect(
    clippy::suboptimal_flops,
    reason = "the official tool rounds the same way"
)]
fn hexadecimal_float(text: &str) -> Option<f64> {
    let (digits, power) = text.trim_end_matches(['f', 'd']).split_once('p')?;
    let power: i32 = power.parse().ok()?;
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let mut value = 0.0;
    for digit in whole.chars().chain(fraction.chars()) {
        value = value * 16.0 + f64::from(digit.to_digit(16)?);
    }
    let places = i32::try_from(fraction.len()).ok()? * 4;
    Some(value * 2.0_f64.powi(power - places))
}

pub(super) fn explicit_initialization(options: &mut Options<'_>) -> Check {
    let only_references = options.flag("onlyObjectReferences", false);
    Box::new(move |source, found| {
        for field in source.all(Kind::VariableDef) {
            let is_field = source.is(source.parent(field), Kind::Objblock);
            let assign = source.child(field, Kind::Assign);
            let value = assign
                .and_then(|assign| source.child(assign, Kind::Expr))
                .and_then(|expression| source.first(expression));
            let Some(value) = value.filter(|_| is_field && !is_constant_field(source, field))
            else {
                continue;
            };
            let is_default = source.kind(value) == Kind::LiteralNull
                || (!only_references && is_default(source, field, value));
            if is_default && let Some(name) = source.child(field, Kind::Ident) {
                found.node(source, name, "Java already sets this value");
            }
        }
    })
}

fn is_constant_field(source: &Source<'_, '_>, field: Ref) -> bool {
    let owner = source.parent(field).and_then(|body| source.parent(body));
    source.has_modifier(field, Kind::Final)
        || source.is(owner, Kind::InterfaceDef)
        || source.is(owner, Kind::AnnotationDef)
}

fn is_default(source: &Source<'_, '_>, field: Ref, at: Ref) -> bool {
    let ty = source.child(field, Kind::Type);
    let Some(ty) = ty.and_then(|ty| source.first(ty)) else {
        return false;
    };
    let is_number = matches!(
        source.kind(at),
        Kind::NumInt | Kind::NumLong | Kind::NumFloat | Kind::NumDouble
    );
    match source.kind(ty) {
        Kind::LiteralBoolean => source.kind(at) == Kind::LiteralFalse,
        Kind::LiteralChar if source.text(at) == r"'\0'" => true,
        Kind::LiteralChar
        | Kind::LiteralByte
        | Kind::LiteralShort
        | Kind::LiteralInt
        | Kind::LiteralLong
        | Kind::LiteralFloat
        | Kind::LiteralDouble => is_number && value(source.text(at)) == Some(0.0),
        _ => false,
    }
}
