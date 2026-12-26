//! Keeps values.
#![allow(dead_code)]

use std::{
    collections::HashMap,
    fmt::{self, Display},
};

/// A value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value<'a, T: Display = u8>
where
    T: Clone,
{
    Text(&'a str), // borrowed
    Number { value: T, unit: Option<char> },
    Nothing = 3,
}

const LIMIT: usize = 1 << 4;
static NAMES: &[&str] = &["one", "two"];

macro_rules! twice {
    ($value:expr) => {
        $value * 2
    };
}

pub trait Store<K> {
    type Item;
    fn get(&self, key: K) -> Option<&Self::Item>;
}

impl<'a, T> Store<u8> for HashMap<u8, Value<'a, T>>
where
    T: Display + Clone,
{
    type Item = Value<'a, T>;

    fn get(&self, key: u8) -> Option<&Self::Item> {
        self.iter().filter(|(name, _)| **name == key).map(|(_, value)| value).next()
    }
}

fn run(mut values: Vec<(u8, String)>) -> Result<(), fmt::Error> {
    let [first, .., last] = &values[..] else {
        return Err(fmt::Error);
    };
    let text = r#"raw "text""#;
    'outer: loop {
        match first.0 {
            0 | 1 if last.1.len() > 2 => break 'outer,
            2..=9 => {
                /* nothing */
            }
            _ => println!("{} {text:?}", twice!(LIMIT + 1)),
        }
        while let Some((number, _)) = values.pop() {
            if number as usize >= LIMIT && !text.is_empty() {
                continue;
            }
        }
    }
    let add = |a: i32, b| -> i32 { a + b - -1 };
    let _ = add(1, 2)..=(3 * 4) % 5;
    unsafe_free()?;
    Ok(())
}

fn unsafe_free() -> Result<(), fmt::Error> { Ok(()) }
