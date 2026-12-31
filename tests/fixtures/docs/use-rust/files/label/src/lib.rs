pub fn label(name: &str, cents: u32) -> String {
    dbg!(cents);
    return format!("{name}: {}.{:02}",cents / 100, cents % 100);
}

#[cfg(test)]
mod tests {
    #[test]
    fn shows_two_digits() {
        assert_eq!(super::label("tea", 405), "tea: 4.05");
    }
}
