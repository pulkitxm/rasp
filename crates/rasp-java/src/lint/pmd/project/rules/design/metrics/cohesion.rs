use std::collections::BTreeMap;

use crate::ast::{Class, Data, Id};
use crate::lint::pmd::types::{ClassId, FieldId, Variable};
use crate::lint::pmd::{File, expressions, tree};

type Bits = Vec<u64>;

#[expect(
    clippy::integer_division,
    reason = "the division is meant to round down"
)]
pub(crate) fn cohesion(file: &File<'_>, id: Id, class: &Class<'_>) -> (usize, usize) {
    let methods: Vec<Id> = class
        .members
        .iter()
        .copied()
        .filter(|member| tree::method(file, *member).is_some_and(|method| !method.constructor))
        .collect();
    let Some(owner) = file.types().declared_class(id) else {
        return (0, 0);
    };
    let mut fields = BTreeMap::new();
    let mut groups: BTreeMap<Bits, usize> = BTreeMap::new();
    for method in &methods {
        *groups
            .entry(accessed(file, *method, owner, &mut fields))
            .or_default() += 1;
    }
    let pairs = methods.len() * methods.len().saturating_sub(1) / 2;
    (related(&groups), pairs)
}

#[expect(
    clippy::integer_division,
    reason = "the division is meant to round down"
)]
fn accessed(
    file: &File<'_>,
    method: Id,
    owner: ClassId,
    fields: &mut BTreeMap<FieldId, usize>,
) -> Bits {
    let types = file.types();
    let mut bits = Bits::new();
    file.ast.walk(method, &mut |id, _| {
        let is_name = matches!(
            file.data(id),
            Data::Identifier { .. } | Data::MemberSelect { .. }
        );
        if is_name
            && expressions::accessed(file, id).is_some()
            && let Some(Variable::Field { field, .. }) = types.reference(id)
            && types.field(field).owner == owner
        {
            let next = fields.len();
            let index = *fields.entry(field).or_insert(next);
            if bits.len() <= index / 64 {
                bits.resize(index / 64 + 1, 0);
            }
            if let Some(word) = bits.get_mut(index / 64) {
                *word |= 1 << (index % 64);
            }
        }
        true
    });
    bits
}

#[expect(
    clippy::integer_division,
    reason = "the division is meant to round down"
)]
fn related(groups: &BTreeMap<Bits, usize>) -> usize {
    let groups: Vec<(&Bits, usize)> = groups
        .iter()
        .filter(|(bits, _)| !bits.is_empty())
        .map(|(bits, count)| (bits, *count))
        .collect();
    let mut pairs = 0;
    for (index, (left, count)) in groups.iter().enumerate() {
        pairs += count * (count - 1) / 2;
        for (right, other) in groups.iter().skip(index + 1) {
            if left
                .iter()
                .zip(*right)
                .any(|(left, right)| left & right != 0)
            {
                pairs += count * other;
            }
        }
    }
    pairs
}
