use std::rc::Rc;

use super::model::{Engine, FieldId, FieldOrigin, MethodOrigin, Ty, access};
use super::scope::Variable;
use super::source::variable_node;
use crate::ast::{BinaryOp, Data, Id, LiteralKind, UnaryOp};
use crate::literal::{string_value, text_block_value};

const MOST_TEXT: usize = 32 << 20;

#[derive(Debug, Clone, PartialEq)]
pub enum Constant {
    Bool(bool),
    Char(u16),
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Text(Rc<str>),
    Array(Rc<[Self]>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Folded {
    pub value: Constant,
    pub is_constant: bool,
}

fn java_number(value: f64, digits: &str) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value.is_infinite() {
        return format!("{sign}Infinity");
    }
    if value == 0.0 {
        return format!("{sign}0.0");
    }
    let digits = digits.trim_start_matches('-');
    let (mantissa, exponent) = digits.split_once('e').unwrap_or((digits, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let mantissa: String = mantissa.chars().filter(|c| *c != '.').collect();
    if !(-3..7).contains(&exponent) {
        let (first, rest) = mantissa.split_at(1);
        let rest = if rest.is_empty() { "0" } else { rest };
        return format!("{sign}{first}.{rest}E{exponent}");
    }
    if exponent < 0 {
        let zeros = "0".repeat(usize::try_from(-exponent - 1).unwrap_or(0));
        return format!("{sign}0.{zeros}{mantissa}");
    }
    let whole = usize::try_from(exponent + 1).unwrap_or(1);
    let padded = format!("{mantissa:0<whole$}");
    let (left, right) = padded.split_at(whole);
    let right = if right.is_empty() { "0" } else { right };
    format!("{sign}{left}.{right}")
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "the conversions of the language"
)]
impl Constant {
    #[must_use]
    pub const fn is_number(&self) -> bool {
        !matches!(self, Self::Bool(_) | Self::Text(_) | Self::Array(_))
    }

    #[must_use]
    pub const fn int(&self) -> Option<i32> {
        match self {
            Self::Int(value) => Some(*value),
            _ => None,
        }
    }

    #[must_use]
    pub fn long(&self) -> i64 {
        match self {
            Self::Char(value) => i64::from(*value),
            Self::Byte(value) => i64::from(*value),
            Self::Short(value) => i64::from(*value),
            Self::Int(value) => i64::from(*value),
            Self::Long(value) => *value,
            Self::Float(value) => *value as i64,
            Self::Double(value) => *value as i64,
            _ => 0,
        }
    }

    fn narrow(&self) -> i32 {
        match self {
            Self::Float(value) => *value as i32,
            Self::Double(value) => *value as i32,
            other => other.long() as i32,
        }
    }

    #[must_use]
    pub fn double(&self) -> f64 {
        match self {
            Self::Float(value) => f64::from(*value),
            Self::Double(value) => *value,
            other => other.long() as f64,
        }
    }

    fn float(&self) -> f32 {
        match self {
            Self::Float(value) => *value,
            Self::Double(value) => *value as f32,
            other => other.long() as f32,
        }
    }

    fn coerced(&self, ty: Ty) -> Option<Self> {
        if !self.is_number() {
            return None;
        }
        Some(match ty {
            Ty::CHAR => Self::Char(self.narrow() as u16),
            Ty::BYTE => Self::Byte(self.narrow() as i8),
            Ty::SHORT => Self::Short(self.narrow() as i16),
            Ty::INT => Self::Int(self.narrow()),
            Ty::LONG => Self::Long(self.long()),
            Ty::FLOAT => Self::Float(self.float()),
            Ty::DOUBLE => Self::Double(self.double()),
            _ => return None,
        })
    }

    fn promoted(&self) -> Option<Self> {
        match self {
            Self::Char(_) | Self::Byte(_) | Self::Short(_) => Some(Self::Int(self.narrow())),
            _ => self.is_number().then(|| self.clone()),
        }
    }

    fn pair(&self, other: &Self) -> Option<(Self, Self)> {
        if !self.is_number() || !other.is_number() {
            return None;
        }
        let either = |wanted: fn(&Self) -> bool| wanted(self) || wanted(other);
        let ty = if either(|value| matches!(value, Self::Double(_))) {
            Ty::DOUBLE
        } else if either(|value| matches!(value, Self::Float(_))) {
            Ty::FLOAT
        } else if either(|value| matches!(value, Self::Long(_))) {
            Ty::LONG
        } else {
            Ty::INT
        };
        Some((self.coerced(ty)?, other.coerced(ty)?))
    }

    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Bool(value) => value.to_string(),
            Self::Char(value) => String::from_utf16_lossy(&[*value]),
            Self::Float(value) => java_number(f64::from(*value), &format!("{value:e}")),
            Self::Double(value) => java_number(*value, &format!("{value:e}")),
            Self::Text(value) => value.to_string(),
            Self::Array(_) => String::new(),
            other => other.long().to_string(),
        }
    }

    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Bool(_) => "Boolean",
            Self::Char(_) => "Character",
            Self::Byte(_) => "Byte",
            Self::Short(_) => "Short",
            Self::Int(_) => "Integer",
            Self::Long(_) => "Long",
            Self::Float(_) => "Float",
            Self::Double(_) => "Double",
            Self::Text(_) => "String",
            Self::Array(_) => "array",
        }
    }

    fn unary(&self, op: UnaryOp) -> Option<Self> {
        if let (UnaryOp::Not, Self::Bool(value)) = (op, self) {
            return Some(Self::Bool(!value));
        }
        let value = self.promoted()?;
        Some(match (op, value) {
            (UnaryOp::Plus, value) => value,
            (UnaryOp::Minus, Self::Int(value)) => Self::Int(value.wrapping_neg()),
            (UnaryOp::Minus, Self::Long(value)) => Self::Long(value.wrapping_neg()),
            (UnaryOp::Minus, Self::Float(value)) => Self::Float(-value),
            (UnaryOp::Minus, Self::Double(value)) => Self::Double(-value),
            (UnaryOp::Complement, Self::Int(value)) => Self::Int(!value),
            (UnaryOp::Complement, Self::Long(value)) => Self::Long(!value),
            _ => return None,
        })
    }

    fn binary(&self, op: BinaryOp, other: &Self) -> Option<Self> {
        match op {
            BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::UnsignedShiftRight => {
                self.shifted(op, other)
            }
            BinaryOp::Plus if matches!(self, Self::Text(_)) || matches!(other, Self::Text(_)) => {
                Some(Self::Text((self.text() + &other.text()).into()))
            }
            _ => {
                if let (Self::Bool(a), Self::Bool(b)) = (self, other) {
                    return Some(Self::Bool(match op {
                        BinaryOp::Or | BinaryOp::BitOr => *a || *b,
                        BinaryOp::And | BinaryOp::BitAnd => *a && *b,
                        BinaryOp::BitXor | BinaryOp::NotEqual => a != b,
                        BinaryOp::Equal => a == b,
                        _ => return None,
                    }));
                }
                match self.pair(other)? {
                    (Self::Int(a), Self::Int(b)) => int_operation(op, a, b),
                    (Self::Long(a), Self::Long(b)) => long_operation(op, a, b),
                    (Self::Float(a), Self::Float(b)) => {
                        let bits = a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan();
                        compared(op, bits, a <= b, a < b).or_else(|| {
                            Some(Self::Float(match op {
                                BinaryOp::Plus => a + b,
                                BinaryOp::Minus => a - b,
                                BinaryOp::Multiply => a * b,
                                BinaryOp::Divide => a / b,
                                BinaryOp::Remainder => a % b,
                                _ => return None,
                            }))
                        })
                    }
                    (Self::Double(a), Self::Double(b)) => {
                        let bits = a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan();
                        compared(op, bits, a <= b, a < b).or_else(|| {
                            Some(Self::Double(match op {
                                BinaryOp::Plus => a + b,
                                BinaryOp::Minus => a - b,
                                BinaryOp::Multiply => a * b,
                                BinaryOp::Divide => a / b,
                                BinaryOp::Remainder => a % b,
                                _ => return None,
                            }))
                        })
                    }
                    _ => None,
                }
            }
        }
    }

    fn shifted(&self, op: BinaryOp, other: &Self) -> Option<Self> {
        let by = other.promoted()?;
        if !matches!(by, Self::Int(_) | Self::Long(_)) {
            return None;
        }
        let by = by.long() as u32;
        match (self.promoted()?, op) {
            (Self::Int(value), BinaryOp::ShiftLeft) => Some(Self::Int(value.wrapping_shl(by))),
            (Self::Int(value), BinaryOp::ShiftRight) => Some(Self::Int(value.wrapping_shr(by))),
            (Self::Int(value), _) => Some(Self::Int(
                value.cast_unsigned().wrapping_shr(by).cast_signed(),
            )),
            (Self::Long(value), BinaryOp::ShiftLeft) => Some(Self::Long(value.wrapping_shl(by))),
            (Self::Long(value), BinaryOp::ShiftRight) => Some(Self::Long(value.wrapping_shr(by))),
            (Self::Long(value), _) => Some(Self::Long(
                value.cast_unsigned().wrapping_shr(by).cast_signed(),
            )),
            _ => None,
        }
    }
}

const fn compared(op: BinaryOp, same: bool, at_most: bool, below: bool) -> Option<Constant> {
    Some(Constant::Bool(match op {
        BinaryOp::Equal => same,
        BinaryOp::NotEqual => !same,
        BinaryOp::LessEqual => at_most,
        BinaryOp::Greater => !at_most,
        BinaryOp::Less => below,
        BinaryOp::GreaterEqual => !below,
        _ => return None,
    }))
}

const fn int_operation(op: BinaryOp, a: i32, b: i32) -> Option<Constant> {
    let value = match op {
        BinaryOp::BitOr => a | b,
        BinaryOp::BitXor => a ^ b,
        BinaryOp::BitAnd => a & b,
        BinaryOp::Plus => a.wrapping_add(b),
        BinaryOp::Minus => a.wrapping_sub(b),
        BinaryOp::Multiply => a.wrapping_mul(b),
        BinaryOp::Divide if b != 0 => a.wrapping_div(b),
        BinaryOp::Remainder if b != 0 => a.wrapping_rem(b),
        _ => return compared(op, a == b, a <= b, a < b),
    };
    Some(Constant::Int(value))
}

const fn long_operation(op: BinaryOp, a: i64, b: i64) -> Option<Constant> {
    let value = match op {
        BinaryOp::BitOr => a | b,
        BinaryOp::BitXor => a ^ b,
        BinaryOp::BitAnd => a & b,
        BinaryOp::Plus => a.wrapping_add(b),
        BinaryOp::Minus => a.wrapping_sub(b),
        BinaryOp::Multiply => a.wrapping_mul(b),
        BinaryOp::Divide if b != 0 => a.wrapping_div(b),
        BinaryOp::Remainder if b != 0 => a.wrapping_rem(b),
        _ => return compared(op, a == b, a <= b, a < b),
    };
    Some(Constant::Long(value))
}

fn integral(text: &str) -> u64 {
    if let Some(text) = text.strip_prefix('-') {
        return integral(text.trim_start()).wrapping_neg();
    }
    let text = text.trim_end_matches(['l', 'L']).replace('_', "");
    let (digits, base) = match text.as_bytes() {
        [b'0', b'x' | b'X', ..] => (text.get(2..), 16),
        [b'0', b'b' | b'B', ..] => (text.get(2..), 2),
        [b'0', _, ..] => (text.get(1..), 8),
        _ => (Some(text.as_str()), 10),
    };
    u64::from_str_radix(digits.unwrap_or_default(), base).unwrap_or(0)
}

fn floating(text: &str) -> f64 {
    if let Some(text) = text.strip_prefix('-') {
        return -floating(text.trim_start());
    }
    let text = text.replace('_', "").to_ascii_lowercase();
    let Some(hex) = text.strip_prefix("0x") else {
        return text.trim_end_matches(['f', 'd']).parse().unwrap_or(0.0);
    };
    let (digits, exponent) = hex.split_once('p').unwrap_or((hex, "0"));
    let mut exponent: i32 = exponent.trim_end_matches(['f', 'd']).parse().unwrap_or(0);
    let mut value = 0.0_f64;
    let mut fraction = false;
    for c in digits.chars() {
        match c.to_digit(16) {
            Some(digit) => {
                value = value.mul_add(16.0, f64::from(digit));
                exponent -= if fraction { 4 } else { 0 };
            }
            None => fraction = true,
        }
    }
    value * 2.0_f64.powi(exponent)
}

impl Engine<'_, '_> {
    pub(super) fn constant(&mut self, node: Id) -> Option<Constant> {
        self.fold(node).map(|folded| folded.value)
    }

    pub(super) fn fold(&mut self, node: Id) -> Option<Folded> {
        let node = self.strip(node);
        if let Some(known) = self.constants.get(&node) {
            return known.clone();
        }
        let mut spine = vec![node];
        while let Some(Data::Binary { left, .. }) = spine.last().map(|id| self.file.data(*id)) {
            let left = self.strip(*left);
            if self.constants.contains_key(&left) {
                break;
            }
            spine.push(left);
        }
        while spine.len() > 1 {
            if let Some(inner) = spine.pop() {
                drop(self.fold_one(inner));
            }
        }
        self.fold_one(node)
    }

    fn spend_text(&mut self, left: &Constant, right: &Constant) -> Option<()> {
        let length = |value: &Constant| match value {
            Constant::Text(text) => text.len(),
            _ => 0,
        };
        self.joined_text += length(left) + length(right);
        (self.joined_text <= MOST_TEXT).then_some(())
    }

    fn fold_one(&mut self, node: Id) -> Option<Folded> {
        if let Some(known) = self.constants.get(&node) {
            return known.clone();
        }
        drop(self.constants.insert(node, None));
        self.inference.nested += 1;
        let found = if self.inference.nested > 200 {
            None
        } else {
            self.compute_constant(node)
        };
        self.inference.nested -= 1;
        drop(self.constants.insert(node, found.clone()));
        found
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "the conversions of the language"
    )]
    fn literal_constant(&self, node: Id, kind: LiteralKind) -> Option<Constant> {
        let node = &self.file.ast[node];
        let text = self.file.text(node.start, node.end);
        let inner = || text.get(1..text.len().checked_sub(1)?).map(string_value);
        Some(match kind {
            LiteralKind::Int => Constant::Int(integral(text) as i32),
            LiteralKind::Long => Constant::Long(integral(text) as i64),
            LiteralKind::Float => Constant::Float(floating(text) as f32),
            LiteralKind::Double => Constant::Double(floating(text)),
            LiteralKind::Char => Constant::Char(inner()?.encode_utf16().next()?),
            LiteralKind::String => Constant::Text(inner()?.into()),
            LiteralKind::TextBlock => Constant::Text(text_block_value(text).into()),
            LiteralKind::Boolean => Constant::Bool(text == "true"),
            LiteralKind::Null => return None,
        })
    }

    fn compute_constant(&mut self, node: Id) -> Option<Folded> {
        match self.file.data(node) {
            Data::Literal { kind } => Some(Folded {
                value: self.literal_constant(node, *kind)?,
                is_constant: true,
            }),
            Data::Unary { op, expr } => {
                let folded = self.fold(*expr)?;
                Some(Folded {
                    value: folded.value.unary(*op)?,
                    is_constant: folded.is_constant,
                })
            }
            Data::Binary { op, left, right } => {
                let left = self.fold(*left)?;
                let right = self.fold(*right)?;
                self.spend_text(&left.value, &right.value)?;
                Some(Folded {
                    value: left.value.binary(*op, &right.value)?,
                    is_constant: left.is_constant && right.is_constant,
                })
            }
            Data::Conditional {
                condition,
                then,
                otherwise,
            } => {
                let condition = self.fold(*condition)?;
                let then = self.fold(*then)?;
                let otherwise = self.fold(*otherwise)?;
                let is_constant =
                    condition.is_constant && then.is_constant && otherwise.is_constant;
                let chosen = if condition.value == Constant::Bool(true) {
                    then
                } else {
                    otherwise
                };
                Some(Folded {
                    value: chosen.value,
                    is_constant,
                })
            }
            Data::TypeCast { ty, expr } => {
                let ty = self.type_of_node(*ty);
                let folded = self.fold(*expr)?;
                let value = match ty {
                    Ty::BOOLEAN => Some(folded.value).filter(|v| matches!(v, Constant::Bool(_))),
                    Ty::STRING => Some(folded.value).filter(|v| matches!(v, Constant::Text(_))),
                    _ => folded.value.coerced(ty),
                };
                Some(Folded {
                    value: value?,
                    is_constant: folded.is_constant,
                })
            }
            Data::NewArray {
                ty: None,
                initializers: Some(items),
                ..
            } => {
                let mut values = Vec::new();
                let mut is_constant = true;
                for item in items {
                    let folded = self.fold(*item)?;
                    is_constant &= folded.is_constant;
                    values.push(folded.value);
                }
                Some(Folded {
                    value: Constant::Array(values.into()),
                    is_constant,
                })
            }
            Data::Identifier { .. } => self.variable_constant(node),
            Data::MemberSelect { expr, .. } => {
                let Some(Variable::Field { field, .. }) = self.reference(node) else {
                    return None;
                };
                let value = self.field_constant(field)?;
                let expr = self.strip(*expr);
                let is_named = self.named_type(expr).is_some();
                let ty = self.field_type(field);
                Self::coerce_variable(ty, value, is_named)
            }
            _ => None,
        }
    }

    fn variable_constant(&mut self, node: Id) -> Option<Folded> {
        let variable = self.reference(node)?;
        let declaration = match variable {
            Variable::Field { field, .. } => {
                if self.field(field).flags & access::FINAL == 0 {
                    return None;
                }
                if let Some(value) = self.field_constant(field) {
                    let ty = self.field_type(field);
                    return Self::coerce_variable(ty, value, true);
                }
                self.field_declaration(field)?
            }
            Variable::Local(declaration) => {
                if !self.is_final_local(declaration) {
                    return None;
                }
                declaration
            }
        };
        let init = variable_node(self.file, declaration)?.init?;
        if self.is_constant_creation(init) {
            return None;
        }
        let folded = self.fold(init)?;
        let ty = self.variable_type(declaration);
        Self::coerce_variable(ty, folded.value, folded.is_constant)
    }

    fn coerce_variable(ty: Ty, value: Constant, is_constant: bool) -> Option<Folded> {
        let value = if ty.is_numeric() {
            value.coerced(ty)?
        } else {
            value
        };
        Some(Folded {
            value,
            is_constant: is_constant && (ty.is_primitive() || ty == Ty::STRING),
        })
    }

    pub(super) fn field_declaration(&self, field: FieldId) -> Option<Id> {
        match self.field(field).origin {
            FieldOrigin::Source(node) => Some(node),
            _ => None,
        }
    }

    pub(super) fn method_declaration(&self, method: super::model::MethodId) -> Option<Id> {
        match self.method(method).origin {
            MethodOrigin::Source(node) => Some(node),
            _ => None,
        }
    }

    pub(super) fn field_constant(&mut self, field: FieldId) -> Option<Constant> {
        match self.field(field).origin {
            FieldOrigin::Table {
                ty,
                value: Some(value),
            } => Some(match ty {
                "J" => Constant::Long(value.parse().ok()?),
                "F" => Constant::Float(value.parse().ok()?),
                "D" => Constant::Double(value.parse().ok()?),
                "Z" | "B" | "C" | "S" | "I" => Constant::Int(value.parse().ok()?),
                _ => Constant::Text(unescape(value).into()),
            }),
            FieldOrigin::Source(node) => {
                if self.field(field).flags & (access::STATIC | access::FINAL)
                    != access::STATIC | access::FINAL
                {
                    return None;
                }
                let init = variable_node(self.file, node)?.init?;
                if self.is_constant_creation(init) {
                    return None;
                }
                let value = self.constant(init)?;
                let ty = self.variable_type(node);
                (ty.is_primitive() || ty == Ty::STRING).then_some(value)
            }
            _ => None,
        }
    }
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                Some(other) => other,
                None => break,
            },
            other => other,
        });
    }
    out
}
