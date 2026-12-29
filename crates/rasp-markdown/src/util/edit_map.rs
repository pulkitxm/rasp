use crate::event::Event;
use alloc::{collections::BTreeMap, vec::Vec};

fn shift_links(events: &mut [Event], jumps: &[(usize, usize, usize)]) {
    let mut jump_index = 0;
    let mut index = 0;
    let mut add = 0;
    let mut rm = 0;

    while index < events.len() {
        let rm_curr = rm;

        while jump_index < jumps.len() && jumps[jump_index].0 <= index {
            add = jumps[jump_index].2;
            rm = jumps[jump_index].1;
            jump_index += 1;
        }

        if rm > rm_curr {
            index += rm - rm_curr;
        } else {
            if let Some(link) = &events[index].link
                && let Some(next) = link.next
            {
                events[next].link.as_mut().unwrap().previous = Some(index + add - rm);

                while jump_index < jumps.len() && jumps[jump_index].0 <= next {
                    add = jumps[jump_index].2;
                    rm = jumps[jump_index].1;
                    jump_index += 1;
                }

                events[index].link.as_mut().unwrap().next = Some(next + add - rm);
                index = next;
                continue;
            }

            index += 1;
        }
    }
}

#[derive(Debug)]
pub struct EditMap {
    map: BTreeMap<usize, (usize, Vec<Event>)>,
}

impl EditMap {
    pub fn new() -> EditMap {
        EditMap {
            map: BTreeMap::new(),
        }
    }
    pub fn add(&mut self, index: usize, remove: usize, add: Vec<Event>) {
        add_impl(self, index, remove, add, false);
    }
    pub fn add_before(&mut self, index: usize, remove: usize, add: Vec<Event>) {
        add_impl(self, index, remove, add, true);
    }
    pub fn consume(&mut self, events: &mut Vec<Event>) {
        if self.map.is_empty() {
            return;
        }

        let mut jumps = Vec::with_capacity(self.map.len());
        let mut add_acc = 0;
        let mut remove_acc = 0;
        for (at, (remove, add)) in &self.map {
            remove_acc += remove;
            add_acc += add.len();
            jumps.push((*at, remove_acc, add_acc));
        }

        shift_links(events, &jumps);

        let len_before = events.len();
        let mut vecs = Vec::with_capacity(self.map.len() * 2 + 1);
        for (at, (remove, add)) in core::mem::take(&mut self.map).into_iter().rev() {
            vecs.push(events.split_off(at + remove));
            vecs.push(add);
            events.truncate(at);
        }
        vecs.push(events.split_off(0));

        events.reserve(len_before + add_acc - remove_acc);

        while let Some(mut slice) = vecs.pop() {
            events.append(&mut slice);
        }
    }
}

fn add_impl(edit_map: &mut EditMap, at: usize, remove: usize, mut add: Vec<Event>, before: bool) {
    if remove == 0 && add.is_empty() {
        return;
    }

    let edit = edit_map.map.entry(at).or_default();
    edit.0 += remove;

    if before {
        add.append(&mut edit.1);
        edit.1 = add;
    } else {
        edit.1.append(&mut add);
    }
}
