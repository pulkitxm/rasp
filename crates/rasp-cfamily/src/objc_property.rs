/*! The order of Objective-C property attributes, ported from
`clang/lib/Format/ObjCPropertyAttributeOrderFixer.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::collections::BTreeMap;

use rustc_hash::FxHashMap;

use crate::analyzer::{Analyzer, Context};
use crate::kinds::{Kind, ObjC, TT};
use crate::line::{Line, LineType};
use crate::numbers::saturate;
use crate::replacements::{Replacement, Replacements};
use crate::style::FormatStyle;
use crate::token::{FormatToken, Tok};

struct PropertyEntry<'a> {
    index: usize,
    attribute: &'a str,
    value: &'a str,
}

pub struct ObjCPropertyAttributeOrderFixer {
    sort_order: FxHashMap<String, u32>,
}

impl ObjCPropertyAttributeOrderFixer {
    pub fn new(style: &FormatStyle) -> Self {
        Self {
            sort_order: style
                .objc_property_attribute_order
                .iter()
                .cloned()
                .zip(0..)
                .collect(),
        }
    }

    fn ordinal(&mut self, attribute: &str) -> u32 {
        if let Some(&ordinal) = self.sort_order.get(attribute) {
            return ordinal;
        }
        let ordinal = saturate(self.sort_order.len());
        self.sort_order.insert(attribute.to_owned(), ordinal);
        ordinal
    }

    fn sort_property_attributes(&mut self, fixes: &mut Replacements, begin: Tok<'_>, end: Tok<'_>) {
        if begin.same(end) || begin.nxt().is_some_and(|next| next.same(end)) {
            return;
        }

        let mut entries = BTreeMap::new();
        let mut has_duplicates = false;
        let mut tok = Some(begin);
        while let Some(current) = tok
            && !current.same(end)
        {
            tok = current.nxt();
            if current.is(Kind::Comma) {
                continue;
            }
            if current.is_none_of((Kind::Identifier, Kind::KwClass)) {
                return;
            }

            let attribute = current.text.get();
            let mut value = "";
            if let Some(equal) = tok.filter(|next| next.is(Kind::Equal)) {
                let Some(name) = equal.nxt().filter(|name| name.is(Kind::Identifier)) else {
                    return;
                };
                value = name.text.get();
                tok = name.nxt();
            }

            let ordinal = self.ordinal(attribute);
            let index = entries.len();
            if entries.contains_key(&ordinal) {
                has_duplicates = true;
                continue;
            }
            entries.insert(
                ordinal,
                PropertyEntry {
                    index,
                    attribute,
                    value,
                },
            );
        }

        if !has_duplicates && entries.values().is_sorted_by_key(|entry| entry.index) {
            return;
        }

        let mut text = String::new();
        for entry in entries.values() {
            if !text.is_empty() {
                text.push_str(", ");
            }
            text.push_str(entry.attribute);
            if !entry.value.is_empty() {
                text.push('=');
                text.push_str(entry.value);
            }
        }

        let Some(last) = end.prev() else { return };
        let _ = fixes.add(Replacement::range(
            begin.start_of_non_whitespace(),
            last.end_loc(),
            text,
        ));
    }

    fn analyze_property(&mut self, fixes: &mut Replacements, tok: Tok<'_>) {
        let Some(l_paren) = tok
            .nxt()
            .filter(|property| property.is(ObjC::Property))
            .and_then(FormatToken::next_non_comment)
            .filter(|l_paren| l_paren.is(Kind::LParen))
        else {
            return;
        };
        if let (Some(begin), Some(r_paren)) = (l_paren.nxt(), l_paren.matching()) {
            self.sort_property_attributes(fixes, begin, r_paren);
        }
    }
}

impl Analyzer for ObjCPropertyAttributeOrderFixer {
    fn analyze<'a>(
        &mut self,
        _context: &Context<'a, '_>,
        _style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32) {
        let mut fixes = Replacements::default();
        for line in lines {
            if !line.affected.get()
                || !line.is(LineType::ObjCProperty)
                || line.first.finalized.get()
            {
                continue;
            }
            let last = line.last();
            let mut tok = Some(line.first);
            while let Some(current) = tok
                && !current.same(last)
            {
                if current.is(TT::ObjCProperty) {
                    self.analyze_property(&mut fixes, current);
                    break;
                }
                tok = current.nxt();
            }
        }
        (fixes, 0)
    }
}
