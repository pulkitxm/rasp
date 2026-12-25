/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use crate::buf::cel::{Kind, Type};

pub(super) const FIELD: &str = "FieldRules";
pub(super) const MESSAGE: &str = "MessageRules";
pub(super) const REPEATED: &str = "RepeatedRules";
pub(super) const MAP: &str = "MapRules";
pub(super) const CEL: &str = "Rule";
pub(super) const PREDEFINED: &str = "PredefinedRules";
pub(super) const ONEOF: &str = "MessageOneofRule";
pub(super) const MOMENT: &str = "Timestamp";

const NUMBERS: &[(i32, &str)] = &[
    (1, "const"),
    (2, "lt"),
    (3, "lte"),
    (4, "gt"),
    (5, "gte"),
    (6, "in"),
    (7, "not_in"),
    (8, "example"),
];
const LONGS: &[(i32, &str)] = &[
    (1, "const"),
    (2, "lt"),
    (3, "lte"),
    (4, "gt"),
    (5, "gte"),
    (6, "in"),
    (7, "not_in"),
    (9, "example"),
];
const FLOATS: &[(i32, &str)] = &[
    (1, "const"),
    (2, "lt"),
    (3, "lte"),
    (4, "gt"),
    (5, "gte"),
    (6, "in"),
    (7, "not_in"),
    (8, "finite"),
    (9, "example"),
];
const STRINGS: &[(i32, &str)] = &[
    (1, "const"),
    (19, "len"),
    (2, "min_len"),
    (3, "max_len"),
    (20, "len_bytes"),
    (4, "min_bytes"),
    (5, "max_bytes"),
    (6, "pattern"),
    (7, "prefix"),
    (8, "suffix"),
    (9, "contains"),
    (23, "not_contains"),
    (10, "in"),
    (11, "not_in"),
    (12, "email"),
    (13, "hostname"),
    (14, "ip"),
    (15, "ipv4"),
    (16, "ipv6"),
    (17, "uri"),
    (18, "uri_ref"),
    (21, "address"),
    (22, "uuid"),
    (33, "tuuid"),
    (26, "ip_with_prefixlen"),
    (27, "ipv4_with_prefixlen"),
    (28, "ipv6_with_prefixlen"),
    (29, "ip_prefix"),
    (30, "ipv4_prefix"),
    (31, "ipv6_prefix"),
    (32, "host_and_port"),
    (35, "ulid"),
    (37, "protobuf_fqn"),
    (38, "protobuf_dot_fqn"),
    (24, "well_known_regex"),
    (25, "strict"),
    (34, "example"),
];
const BYTES: &[(i32, &str)] = &[
    (1, "const"),
    (13, "len"),
    (2, "min_len"),
    (3, "max_len"),
    (4, "pattern"),
    (5, "prefix"),
    (6, "suffix"),
    (7, "contains"),
    (8, "in"),
    (9, "not_in"),
    (10, "ip"),
    (11, "ipv4"),
    (12, "ipv6"),
    (15, "uuid"),
    (14, "example"),
];
const DURATIONS: &[(i32, &str)] = &[
    (2, "const"),
    (3, "lt"),
    (4, "lte"),
    (5, "gt"),
    (6, "gte"),
    (7, "in"),
    (8, "not_in"),
    (9, "example"),
];
const TIMESTAMPS: &[(i32, &str)] = &[
    (2, "const"),
    (3, "lt"),
    (4, "lte"),
    (7, "lt_now"),
    (5, "gt"),
    (6, "gte"),
    (8, "gt_now"),
    (9, "within"),
    (10, "example"),
];
const FIELDS: &[(i32, &str)] = &[
    (1, "float"),
    (2, "double"),
    (3, "int32"),
    (4, "int64"),
    (5, "uint32"),
    (6, "uint64"),
    (7, "sint32"),
    (8, "sint64"),
    (9, "fixed32"),
    (10, "fixed64"),
    (11, "sfixed32"),
    (12, "sfixed64"),
    (13, "bool"),
    (14, "string"),
    (15, "bytes"),
    (16, "enum"),
    (18, "repeated"),
    (19, "map"),
    (20, "any"),
    (21, "duration"),
    (22, "timestamp"),
    (23, "cel"),
    (25, "required"),
    (27, "ignore"),
    (28, "field_mask"),
    (29, "cel_expression"),
];

fn folded(name: &str) -> impl Iterator<Item = u8> {
    let bytes = name.bytes().filter(|byte| *byte != b'_');
    bytes.map(|byte| byte.to_ascii_lowercase())
}

pub(super) fn rules_name(kind: &str) -> Option<&'static str> {
    let kind = kind.strip_suffix("Rules").unwrap_or(kind);
    let mut names = QUALIFIED.iter().copied();
    names.find(|name| {
        let stem = name
            .strip_prefix("buf.validate.")
            .and_then(|name| name.strip_suffix("Rules"));
        stem.is_some_and(|stem| folded(stem).eq(folded(kind)))
    })
}

const QUALIFIED: &[&str] = &[
    "buf.validate.FloatRules",
    "buf.validate.DoubleRules",
    "buf.validate.Int32Rules",
    "buf.validate.Int64Rules",
    "buf.validate.UInt32Rules",
    "buf.validate.UInt64Rules",
    "buf.validate.SInt32Rules",
    "buf.validate.SInt64Rules",
    "buf.validate.Fixed32Rules",
    "buf.validate.Fixed64Rules",
    "buf.validate.SFixed32Rules",
    "buf.validate.SFixed64Rules",
    "buf.validate.BoolRules",
    "buf.validate.StringRules",
    "buf.validate.BytesRules",
    "buf.validate.EnumRules",
    "buf.validate.RepeatedRules",
    "buf.validate.MapRules",
    "buf.validate.AnyRules",
    "buf.validate.DurationRules",
    "buf.validate.TimestampRules",
    "buf.validate.FieldMaskRules",
];

fn fields(kind: &str) -> &'static [(i32, &'static str)] {
    match kind {
        FIELD => FIELDS,
        MESSAGE => &[(3, "cel"), (4, "oneof"), (5, "cel_expression")],
        ONEOF => &[(1, "fields"), (2, "required")],
        CEL => &[(1, "id"), (2, "message"), (3, "expression")],
        PREDEFINED => &[(1, "cel")],
        REPEATED => &[
            (1, "min_items"),
            (2, "max_items"),
            (3, "unique"),
            (4, "items"),
        ],
        MAP => &[
            (1, "min_pairs"),
            (2, "max_pairs"),
            (4, "keys"),
            (5, "values"),
        ],
        MOMENT => &[(1, "seconds"), (2, "nanos")],
        "float" | "double" => FLOATS,
        "int64" => LONGS,
        "string" => STRINGS,
        "bytes" => BYTES,
        "bool" => &[(1, "const"), (2, "example")],
        "enum" => &[
            (1, "const"),
            (2, "defined_only"),
            (3, "in"),
            (4, "not_in"),
            (5, "example"),
        ],
        "any" => &[(2, "in"), (3, "not_in")],
        "duration" => DURATIONS,
        "timestamp" => TIMESTAMPS,
        "field_mask" => &[(1, "const"), (2, "in"), (3, "not_in"), (4, "example")],
        "int32" | "uint32" | "uint64" | "sint32" | "sint64" | "fixed32" | "fixed64"
        | "sfixed32" | "sfixed64" => NUMBERS,
        _ => &[],
    }
}

pub(super) fn field(kind: &str, number: i32) -> Option<&'static str> {
    let found = fields(kind).iter().find(|(found, _)| *found == number);
    found.map(|(_, name)| *name)
}

pub(super) fn number(kind: &str, name: &str) -> Option<i32> {
    let found = fields(kind).iter().find(|(_, found)| *found == name);
    found.map(|(number, _)| *number)
}

pub(super) fn inner(kind: &str, number: i32) -> &'static str {
    match (kind, number) {
        (FIELD, 18) => REPEATED,
        (FIELD, 19) => MAP,
        (FIELD, 23) | (MESSAGE, 3) | (PREDEFINED, 1) => CEL,
        (MESSAGE, 4) => ONEOF,
        (FIELD, 25 | 27 | 29) => "",
        (FIELD, number) => field(FIELD, number).unwrap_or_default(),
        (REPEATED, 4) | (MAP, 4 | 5) => FIELD,
        _ => "",
    }
}

pub(super) fn describe(path: impl IntoIterator<Item = i32>) -> String {
    let mut output = "(buf.validate.field)".to_owned();
    let mut kind = FIELD;
    for number in path {
        let Some(name) = field(kind, number) else {
            break;
        };
        output.push('.');
        output.push_str(name);
        kind = inner(kind, number);
    }
    output
}

pub(super) fn takes_predefined(name: &str) -> bool {
    QUALIFIED.contains(&name)
}

pub(super) fn subject_of(rules: &str) -> Option<Type> {
    let dynamic = || Type::simple(Kind::Dyn);
    Some(
        match rules.strip_prefix("buf.validate.")?.strip_suffix("Rules")? {
            "Any" => Type::simple(Kind::Any),
            "Bool" => Type::simple(Kind::Bool),
            "Bytes" => Type::simple(Kind::Bytes),
            "String" => Type::simple(Kind::String),
            "UInt32" | "UInt64" | "Fixed32" | "Fixed64" => Type::simple(Kind::Uint),
            "Double" | "Float" => Type::simple(Kind::Double),
            "Map" => Type::map(dynamic(), dynamic()),
            "Repeated" => Type::list(dynamic()),
            "Duration" => Type::simple(Kind::Duration),
            "Timestamp" => Type::simple(Kind::Timestamp),
            "FieldMask" => Type::object("google.protobuf.FieldMask"),
            _ => Type::simple(Kind::Int),
        },
    )
}
