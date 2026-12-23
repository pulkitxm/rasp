/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::eval::{Item, Message};
use super::super::features::Feature;
use super::super::lines::Range;
use super::super::option::Place;
use super::super::unit::Edition;
use super::image::{At, Side};

const MAX_DEPTH: usize = 64;
const CPP: [i32; 2] = [1000, 2];
const JAVA: [i32; 2] = [1001, 2];
const FILE_FEATURES: i32 = 50;
const FIELD_FEATURES: i32 = 21;
const CPP_NAMES: &[(i128, &str)] = &[
    (0, "STRING_TYPE_UNKNOWN"),
    (1, "VIEW"),
    (2, "CORD"),
    (3, "STRING"),
];
const JAVA_VERIFY: i128 = 2;

struct Written {
    route: Vec<i32>,
    range: Range,
}

fn is_prefix(prefix: &[i32], route: &[i32]) -> bool {
    route.starts_with(prefix)
}

impl<'i> Side<'i> {
    fn values(&self, unit: usize, place: Place) -> Option<&'i Message> {
        self.evaluated(unit)?.values.get(&place)
    }

    fn slot_number(&self, member: super::super::link::Symbol) -> Option<i32> {
        let number = self.number(Self::type_symbol(member))?;
        i32::try_from(number).ok()
    }

    pub(super) fn option(&self, unit: usize, place: Place, route: &[i32]) -> Option<&'i Item> {
        let mut message = self.values(unit, place)?;
        let (first, rest) = route.split_first()?;
        let mut item = if place == Place::File {
            self.file_option(unit, message, *first)?
        } else {
            self.find(message, *first)?
        };
        for number in rest {
            let Item::Message(inner) = item else {
                return None;
            };
            message = inner;
            item = self.find(message, *number)?;
        }
        Some(item)
    }

    fn find(&self, message: &'i Message, number: i32) -> Option<&'i Item> {
        let mut slots = message.slots.iter();
        let slot = slots.find(|slot| self.slot_number(slot.member) == Some(number))?;
        slot.items.last()
    }

    fn file_option(&self, unit: usize, message: &'i Message, number: i32) -> Option<&'i Item> {
        let mut known = self.file_options.borrow_mut();
        let places = known.entry(unit).or_insert_with(|| {
            let slots = message.slots.iter().enumerate().rev();
            slots
                .filter_map(|(at, slot)| Some((self.slot_number(slot.member)?, at)))
                .collect()
        });
        message.slots.get(*places.get(&number)?)?.items.last()
    }

    fn written(&self, unit: usize, place: Place, wanted: &[i32]) -> Vec<Written> {
        let mut output = Vec::new();
        let Some((message, unit)) = self.values(unit, place).zip(self.unit(unit)) else {
            return output;
        };
        let mut waiting = vec![(message, Vec::new(), false)];
        while let Some((message, route, inside)) = waiting.pop() {
            for slot in &message.slots {
                let Some(number) = self.slot_number(slot.member) else {
                    continue;
                };
                let mut route = route.clone();
                route.push(number);
                if !is_prefix(&route, wanted) && !is_prefix(wanted, &route) {
                    continue;
                }
                let is_recorded = inside || slot.top;
                if let Some(mark) = slot.marks.first()
                    && is_recorded
                {
                    output.push(Written {
                        route: route.clone(),
                        range: unit.lines.range(mark.full),
                    });
                }
                if route.len() < MAX_DEPTH {
                    let messages = slot.items.iter().filter_map(|item| match item {
                        Item::Message(message) => Some(message),
                        _ => None,
                    });
                    waiting.extend(messages.map(|inner| (inner, route.clone(), is_recorded)));
                }
            }
        }
        output.sort_by(|left, right| {
            let by_range = left.range.compare(&right.range);
            by_range.then_with(|| left.route.cmp(&right.route))
        });
        output
    }

    pub(super) fn exact_option_range(
        &self,
        unit: usize,
        place: Place,
        route: &[i32],
    ) -> Option<Range> {
        let written = self.written(unit, place, route);
        let mut exact = written.iter().filter(|found| found.route == route);
        exact.next().map(|found| found.range)
    }

    pub(super) fn option_range(&self, unit: usize, place: Place, route: &[i32]) -> Option<Range> {
        let written = self.written(unit, place, route);
        if let Some(exact) = written.iter().find(|found| found.route == route) {
            return Some(exact.range);
        }
        let mut best: Option<&Written> = None;
        for found in &written {
            if found.route.len() > route.len() {
                return Some(found.range);
            }
            if best.is_none_or(|best| found.route.len() > best.route.len()) {
                best = Some(found);
            }
        }
        best.map(|found| found.range)
    }

    pub(super) fn text_option(&self, unit: usize, route: &[i32]) -> String {
        match self.option(unit, Place::File, route) {
            Some(Item::Text(text)) => String::from_utf8_lossy(text).into_owned(),
            _ => String::new(),
        }
    }

    pub(super) fn flag_option(
        &self,
        unit: usize,
        place: Place,
        route: &[i32],
        default: bool,
    ) -> bool {
        match self.option(unit, place, route) {
            Some(Item::Bool(value)) => *value,
            _ => default,
        }
    }

    pub(super) fn enum_option(&self, unit: usize, place: Place, route: &[i32]) -> Option<i128> {
        match self.option(unit, place, route)? {
            Item::Enum(number) | Item::Int(number) => Some(*number),
            _ => None,
        }
    }

    fn feature(&self, unit: usize, ty: Option<usize>, feature: Feature) -> Option<&'i str> {
        self.linked(unit)?
            .features
            .inherited(self.unit(unit)?, ty, feature)
    }

    fn field_place(&self, field: At) -> usize {
        self.map_field(field).map_or(field.at, |field| field.at)
    }

    pub(super) fn json_format(&self, ty: At) -> &'i str {
        let is_early = self.edition(ty.unit) == Edition::Proto2;
        let default = if is_early {
            "LEGACY_BEST_EFFORT"
        } else {
            "ALLOW"
        };
        self.feature(ty.unit, Some(ty.at), Feature::Json)
            .unwrap_or(default)
    }

    pub(super) fn edition(&self, unit: usize) -> Edition {
        self.unit(unit).map_or(Edition::Proto2, |unit| unit.edition)
    }

    pub(super) fn is_closed(&self, ty: At) -> bool {
        self.unit(ty.unit)
            .zip(self.linked(ty.unit))
            .is_some_and(|(unit, linked)| linked.features.is_closed(unit, ty.at))
    }

    pub(super) fn field_feature(&self, field: At, feature: Feature) -> Option<&'i str> {
        let place = Place::Member(self.field_place(field));
        let own = self.linked(field.unit)?.features.own(place, feature);
        own.or_else(|| self.feature(field.unit, self.member(field)?.parent, feature))
    }

    pub(super) fn utf8_validation(&self, field: At) -> &'i str {
        let is_early = self.edition(field.unit) == Edition::Proto2;
        self.field_feature(field, Feature::Utf8)
            .unwrap_or(if is_early { "NONE" } else { "VERIFY" })
    }

    fn custom_feature(&self, field: At, route: [i32; 2]) -> Option<i128> {
        let [extension, number] = route;
        let own = Place::Member(self.field_place(field));
        self.enum_option(field.unit, own, &[FIELD_FEATURES, extension, number])
            .or_else(|| {
                let route = [FILE_FEATURES, extension, number];
                self.enum_option(field.unit, Place::File, &route)
            })
    }

    fn custom_feature_range(&self, field: At, route: [i32; 2]) -> Option<Range> {
        let [extension, number] = route;
        self.map_field(field).is_none().then_some(())?;
        let own = Place::Member(field.at);
        self.option_range(field.unit, own, &[FIELD_FEATURES, extension, number])
    }

    pub(super) fn cpp_string_type(&self, field: At) -> &'static str {
        let edition = self.edition(field.unit);
        if edition < Edition::Edition2024 {
            let own = Place::Member(self.field_place(field));
            match self.enum_option(field.unit, own, &[1]) {
                Some(0) => return "STRING",
                Some(1) => return "CORD",
                Some(2) => return "STRING_PIECE",
                _ => {}
            }
        }
        let default = if edition < Edition::Edition2024 {
            "STRING"
        } else {
            "VIEW"
        };
        let own = self.custom_feature(field, CPP);
        own.and_then(|own| CPP_NAMES.iter().find(|(number, _)| *number == own))
            .map_or(default, |(_, name)| name)
    }

    pub(super) fn cpp_string_range(&self, field: At) -> Option<Range> {
        let own = Place::Member(field.at);
        self.exact_option_range(field.unit, own, &[1])
            .or_else(|| self.custom_feature_range(field, CPP))
    }

    pub(super) fn java_validation(&self, field: At) -> &'i str {
        let default = self.utf8_validation(field);
        let is_early = self.edition(field.unit) < Edition::Edition2023;
        let route = [27];
        let is_set = self.option(field.unit, Place::File, &route).is_some();
        let verifies = if is_early || is_set {
            self.flag_option(field.unit, Place::File, &route, false)
        } else {
            self.custom_feature(field, JAVA) == Some(JAVA_VERIFY)
        };
        if verifies { "VERIFY" } else { default }
    }

    pub(super) fn java_validation_range(&self, field: At) -> Option<Range> {
        self.exact_option_range(field.unit, Place::File, &[27])
            .or_else(|| self.custom_feature_range(field, JAVA))
    }

    pub(super) fn field_feature_range(&self, field: At, number: i32) -> Option<Range> {
        self.map_field(field).is_none().then_some(())?;
        let own = Place::Member(field.at);
        self.option_range(field.unit, own, &[FIELD_FEATURES, number])
    }

    pub(super) fn type_feature_range(&self, ty: At, number: i32) -> Option<Range> {
        let features = if self.ty(ty)?.is_enum { 7 } else { 12 };
        self.option_range(ty.unit, Place::Type(ty.at), &[features, number])
    }
}
