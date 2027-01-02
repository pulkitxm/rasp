use crate::event::{Event, Kind, Name};

pub fn opt(events: &[Event], index: usize, names: &[Name]) -> usize {
    skip_opt_impl(events, index, names, true)
}

pub fn opt_back(events: &[Event], index: usize, names: &[Name]) -> usize {
    skip_opt_impl(events, index, names, false)
}

pub fn exit(events: &[Event], enter: usize) -> usize {
    let mut index = enter;
    let mut balance = 1;

    while balance > 0 {
        index += 1;
        if events[index].name == events[enter].name {
            match events[index].kind {
                Kind::Enter => balance += 1,
                Kind::Exit => balance -= 1,
            }
        }
    }

    index
}

pub fn to(events: &[Event], index: usize, names: &[Name]) -> usize {
    to_impl(events, index, names, true)
}

pub fn to_back(events: &[Event], index: usize, names: &[Name]) -> usize {
    to_impl(events, index, names, false)
}

fn to_impl(events: &[Event], mut index: usize, names: &[Name], forward: bool) -> usize {
    while index < events.len() {
        let current = &events[index].name;

        if names.contains(current) {
            break;
        }

        index = if forward { index + 1 } else { index - 1 };
    }

    index
}

fn skip_opt_impl(events: &[Event], mut index: usize, names: &[Name], forward: bool) -> usize {
    let mut balance = 0;
    let open = if forward { Kind::Enter } else { Kind::Exit };

    while index < events.len() {
        let current = &events[index].name;

        if !names.contains(current) || events[index].kind != open {
            break;
        }

        index = if forward { index + 1 } else { index - 1 };
        balance += 1;

        loop {
            balance = if events[index].kind == open {
                balance + 1
            } else {
                balance - 1
            };

            let next = if forward {
                index + 1
            } else if index > 0 {
                index - 1
            } else {
                index
            };

            if events[index].name == *current && balance == 0 {
                index = next;
                break;
            }

            index = next;
        }
    }

    index
}
