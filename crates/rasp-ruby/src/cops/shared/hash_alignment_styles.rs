use crate::ast::Node;
use crate::config::Value;
use crate::cop::Cx;
use crate::node::Align;
use crate::source::Range;
use crate::util::signed;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HashStyle {
    Key,
    Separator,
    Table,
    KeywordSplat,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Deltas {
    pub key: i64,
    pub separator: i64,
    pub value: i64,
}

#[must_use]
pub fn is_separator_enforced(cx: &Cx<'_>) -> bool {
    let config = cx.all.for_enabled_cop("Layout/HashAlignment");
    ["EnforcedColonStyle", "EnforcedHashRocketStyle"]
        .iter()
        .filter_map(|key| config.get(key))
        .flat_map(Value::strings)
        .any(|style| style == "separator")
}

#[must_use]
pub fn is_checkable(style: HashStyle, node: Node<'_>) -> bool {
    !matches!(style, HashStyle::Separator | HashStyle::Table)
        || (!node.is_pairs_on_same_line()
            && !node.is_mixed_delimiters()
            && has_alignable_values(node)
            && !has_pair_after_splat_on_same_line(node))
}

fn has_alignable_values(node: Node<'_>) -> bool {
    let pairs = node.pairs();
    !pairs.first().is_some_and(|pair| pair.is_value_omission())
        && !pairs
            .iter()
            .any(|pair| pair.key().map(Node::last_line) != pair.value().map(Node::first_line))
}

fn has_pair_after_splat_on_same_line(node: Node<'_>) -> bool {
    let first = node.pairs().first().copied();
    let children: Vec<_> = node.child_nodes().collect();
    children.windows(2).any(|pair| {
        !pair[1].is_kwsplat_like()
            && !first.is_some_and(|first| first.same(pair[1]))
            && pair[0].last_line() == pair[1].first_line()
    })
}

fn end_column(range: Option<Range<'_>>) -> i64 {
    signed(range.map_or(0, Range::last_column))
}

fn operator_column(pair: Node<'_>) -> i64 {
    signed(pair.loc_operator().map_or(0, Range::column))
}

fn value_column(pair: Node<'_>) -> i64 {
    signed(pair.value().map_or(0, Node::column))
}

fn is_key_multiline(pair: Node<'_>) -> bool {
    pair.key().is_some_and(Node::is_multiline)
}

#[derive(Clone, Copy, Debug)]
pub struct HashLayout<'a> {
    first: Node<'a>,
    operator: i64,
    delimiter: i64,
}

impl<'a> HashLayout<'a> {
    #[must_use]
    pub fn new(first: Node<'a>, pairs: &[Node<'a>]) -> Self {
        let first_column = signed(first.column());
        let widest = |single: bool| {
            pairs
                .iter()
                .filter_map(|pair| pair.key())
                .filter(|key| key.is_single_line() == single)
                .map(|key| {
                    if single {
                        first_column + signed(key.range().size()) + 1
                    } else {
                        signed(key.range().last_column()) + 1
                    }
                })
                .max()
        };
        let has_rocket = pairs.iter().any(|pair| pair.is_hash_rocket());
        Self {
            first,
            operator: widest(true).max(widest(false)).unwrap_or(0),
            delimiter: if has_rocket { 4 } else { 2 },
        }
    }

    #[must_use]
    pub fn first_deltas(&self, style: HashStyle) -> Deltas {
        let first = self.first;
        match style {
            HashStyle::Key => Deltas {
                key: 0,
                separator: key_separator_delta(first),
                value: key_value_delta(first),
            },
            HashStyle::Table => {
                let separator = self.separator_delta(style, first, 0);
                Deltas {
                    key: 0,
                    separator,
                    value: self.value_delta(style, first) - separator,
                }
            }
            HashStyle::Separator | HashStyle::KeywordSplat => Deltas::default(),
        }
    }

    #[must_use]
    pub fn deltas(&self, style: HashStyle, current: Node<'a>) -> Deltas {
        let first = self.first;
        let is_value_style = matches!(style, HashStyle::Separator | HashStyle::Table);
        let is_unaligned = !current.range().begins_its_line()
            && !(is_value_style && current.same(first))
            || (style == HashStyle::Separator
                && (is_key_multiline(first) || is_key_multiline(current)));
        if is_unaligned {
            return Deltas::default();
        }
        let align = if style == HashStyle::Separator {
            Align::Right
        } else {
            Align::Left
        };
        let key = first.key_delta(current, align);
        match style {
            HashStyle::KeywordSplat => Deltas {
                key,
                ..Deltas::default()
            },
            HashStyle::Key => Deltas {
                key,
                separator: key_separator_delta(current),
                value: key_value_delta(current),
            },
            HashStyle::Separator | HashStyle::Table => {
                let shift = if is_key_multiline(current) { 0 } else { key };
                let separator = self.separator_delta(style, current, shift);
                Deltas {
                    key,
                    separator,
                    value: self.value_delta(style, current) - shift - separator,
                }
            }
        }
    }

    fn separator_delta(&self, style: HashStyle, current: Node<'a>, shift: i64) -> i64 {
        if !current.is_hash_rocket() {
            0
        } else if style == HashStyle::Table {
            self.operator - operator_column(current) - shift
        } else {
            self.first.delimiter_delta(current) - shift
        }
    }

    fn value_delta(&self, style: HashStyle, current: Node<'a>) -> i64 {
        if current.is_value_omission() {
            0
        } else if style == HashStyle::Table {
            self.operator + self.delimiter - 1 - value_column(current)
        } else if current.same(self.first) {
            0
        } else {
            end_column(self.first.loc_operator()) + 1 - value_column(current)
        }
    }
}

fn key_separator_delta(pair: Node<'_>) -> i64 {
    if pair.is_hash_rocket() {
        end_column(pair.key().map(Node::range)) + 1 - operator_column(pair)
    } else {
        0
    }
}

fn key_value_delta(pair: Node<'_>) -> i64 {
    if pair.is_value_on_new_line() || pair.is_value_omission() {
        0
    } else {
        end_column(pair.loc_operator()) + 1 - value_column(pair)
    }
}
