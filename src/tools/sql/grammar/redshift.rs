pub(super) const RULES: super::Rules = &[
    super::postgres::FILE,
    super::postgres::QUERY_BUFFER,
    "DatatypeSegment |= DEC [ BracketedArguments ]",
];
