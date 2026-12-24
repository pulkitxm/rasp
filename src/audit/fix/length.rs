use std::str::Chars;

const DEEPEST: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Number,
    Length,
    Any,
}

impl Kind {
    fn with(self, other: Self) -> Option<Self> {
        match (self, other) {
            (Self::Any, kind) | (kind, Self::Any) => Some(kind),
            (one, two) => (one == two).then_some(one),
        }
    }
}

fn is_unit(unit: &str) -> bool {
    const FIXED: [&str; 24] = [
        "%", "cap", "ch", "cm", "cqb", "cqh", "cqi", "cqmax", "cqmin", "cqw", "em", "ex", "ic",
        "in", "lh", "mm", "pc", "pt", "px", "q", "rcap", "rch", "rem", "rlh",
    ];
    const OF_SCREEN: [&str; 6] = ["vb", "vh", "vi", "vmax", "vmin", "vw"];
    FIXED.contains(&unit)
        || OF_SCREEN.contains(&unit)
        || unit
            .strip_prefix(['d', 'l', 's'])
            .is_some_and(|unit| OF_SCREEN.contains(&unit))
}

pub(crate) fn closing(text: &str) -> Option<usize> {
    let mut depth = 0_usize;
    text.char_indices().find_map(|(at, c)| {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(at),
            ')' => depth -= 1,
            _ => {}
        }
        None
    })
}

struct Reader<'a> {
    letters: Chars<'a>,
}

impl<'a> Reader<'a> {
    fn peek(&self) -> Option<char> {
        self.letters.clone().next()
    }

    fn take(&mut self, wanted: impl Fn(char) -> bool) -> &'a str {
        let text = self.letters.as_str();
        let end = text.find(|c| !wanted(c)).unwrap_or(text.len());
        let (taken, rest) = text.split_at(end);
        self.letters = rest.chars();
        taken
    }

    fn space(&mut self) -> bool {
        !self.take(char::is_whitespace).is_empty()
    }

    fn eat(&mut self, wanted: char) -> Option<()> {
        (self.letters.next()? == wanted).then_some(())
    }

    fn number(&mut self) -> Option<(f64, &'a str)> {
        let text = self.letters.as_str();
        if matches!(self.peek(), Some('+' | '-')) {
            _ = self.letters.next();
        }
        let whole = self.take(|c| c.is_ascii_digit());
        if self.peek() == Some('.') {
            _ = self.letters.next();
            if self.take(|c| c.is_ascii_digit()).is_empty() {
                return None;
            }
        } else if whole.is_empty() {
            return None;
        }
        let rest = self.letters.as_str();
        if let Some(power) = rest.strip_prefix('e') {
            let digits = power.strip_prefix(['+', '-']).unwrap_or(power);
            if digits.starts_with(|c: char| c.is_ascii_digit()) {
                self.letters = digits.chars();
                _ = self.take(|c| c.is_ascii_digit());
            }
        }
        let length = text.len() - self.letters.as_str().len();
        let size = text.get(..length)?.parse().ok()?;
        let unit = self.take(|c| c.is_ascii_alphanumeric() || matches!(c, '%' | '_'));
        (unit.is_empty() || is_unit(unit)).then_some((size, unit))
    }

    fn given(&mut self, start: &str) -> Option<Kind> {
        let inside = self.letters.as_str();
        let end = closing(inside)?;
        self.letters = inside.get(end + 1..)?.chars();
        let inside = inside.get(..end)?;
        let name = inside.split(',').next()?.trim().strip_prefix(start)?;
        (!name.is_empty()
            && !name.starts_with(|c: char| c.is_ascii_digit() && start.is_empty())
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')))
        .then_some(Kind::Any)
    }

    fn function(&mut self, name: &str, depth: usize) -> Option<Kind> {
        let (least, most) = match name {
            "env" => return self.given(""),
            "var" => return self.given("--"),
            "calc" => (1, 1),
            "clamp" => (3, 3),
            "max" | "min" => (1, usize::MAX),
            "mod" | "rem" | "round" => (2, 2),
            _ => return None,
        };
        if name == "round" {
            let text = self.letters.as_str().trim_start();
            let way = ["down", "nearest", "to-zero", "up"]
                .iter()
                .find_map(|way| text.strip_prefix(way)?.trim_start().strip_prefix(','));
            if let Some(rest) = way {
                self.letters = rest.chars();
            }
        }
        let mut kind = self.sum(depth)?;
        let mut count = 1;
        while self.peek() == Some(',') {
            _ = self.letters.next();
            kind = kind.with(self.sum(depth)?)?;
            count += 1;
        }
        self.eat(')')?;
        (least..=most).contains(&count).then_some(kind)
    }

    fn value(&mut self, depth: usize) -> Option<Kind> {
        if depth > DEEPEST {
            return None;
        }
        if self.peek() == Some('(') {
            _ = self.letters.next();
            let kind = self.sum(depth + 1)?;
            self.eat(')')?;
            return Some(kind);
        }
        if self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            let name = self.take(|c| c.is_ascii_alphanumeric() || c == '-');
            if self.peek() == Some('(') {
                _ = self.letters.next();
                return self.function(name, depth + 1);
            }
            return matches!(name, "e" | "pi").then_some(Kind::Number);
        }
        let (_, unit) = self.number()?;
        Some(if unit.is_empty() {
            Kind::Number
        } else {
            Kind::Length
        })
    }

    fn product(&mut self, depth: usize) -> Option<Kind> {
        let mut kind = self.value(depth)?;
        loop {
            let before = self.letters.clone();
            _ = self.space();
            let Some(sign) = self.peek().filter(|c| matches!(c, '*' | '/')) else {
                self.letters = before;
                return Some(kind);
            };
            _ = self.letters.next();
            _ = self.space();
            kind = match (kind, sign, self.value(depth)?) {
                (_, '/', Kind::Length) | (Kind::Length, _, Kind::Length) => return None,
                (Kind::Number, _, other) => other,
                (kind, ..) => kind,
            };
        }
    }

    fn sum(&mut self, depth: usize) -> Option<Kind> {
        _ = self.space();
        let mut kind = self.product(depth)?;
        while self.space() && matches!(self.peek(), Some('+' | '-')) {
            _ = self.letters.next();
            if !self.space() {
                return None;
            }
            kind = kind.with(self.product(depth)?)?;
        }
        Some(kind)
    }
}

pub(crate) fn is_length(value: &str) -> bool {
    const WORDS: [&str; 9] = [
        "auto",
        "fit-content",
        "inherit",
        "initial",
        "max-content",
        "min-content",
        "revert",
        "stretch",
        "unset",
    ];
    if WORDS.contains(&value) {
        return true;
    }
    let mut reader = Reader {
        letters: value.chars(),
    };
    if value.contains('(') {
        return !value.starts_with('(')
            && matches!(reader.value(0), Some(Kind::Length | Kind::Any))
            && reader.peek().is_none();
    }
    reader.number().is_some_and(|(size, unit)| {
        reader.peek().is_none() && size >= 0.0 && (!unit.is_empty() || size < f64::EPSILON)
    })
}

#[cfg(test)]
mod tests {
    use super::is_length;

    #[test]
    fn a_value_that_browsers_drop_is_no_length() {
        for value in [
            "auto",
            "0",
            "10.5px",
            ".5em",
            "50dvh",
            "calc(100% - 2rem)",
            "calc((1px + 2px) * -1)",
            "calc(2 * (1px + 2px) / 3)",
            "calc(var(--a-b) + 1px)",
            "calc(var(--a) * var(--b))",
            "min(100%, 20rem)",
            "clamp(1px, 50%, 3px)",
            "var(--h)",
            "var(--h, calc(1px + 2px))",
            "env(safe-area-inset-bottom)",
            "calc(env(safe-area-inset-bottom, 0px) + 1rem)",
            "calc(1e-1px + 2px)",
            "calc(100vh - -2px)",
            "round(up, 10px, 3px)",
            "calc( 1px + 2px )",
        ] {
            assert!(is_length(value), "{value}");
        }
        for value in [
            "",
            "10",
            "-1px",
            "5.px",
            "10rm",
            "100pxx",
            "1px 2px",
            "calc(100%-2rem)",
            "calc(10px -2rem)",
            "calc(10px- 2rem)",
            "calc(100% - 20)",
            "calc(100% - 0)",
            "calc(10px * 3px)",
            "calc(10px / 3px)",
            "calc(100% - $gap)",
            "calc(2 * 3)",
            "calc(1px",
            "calc(1px))",
            "calc(10rm + 1px)",
            "calc()",
            "calc(1px + )",
            "calc(1px 2px)",
            "calc(1px, 2px)",
            "min(100%, 250)",
            "clamp(100px, 50%)",
            "calc(1px) * 2",
            "(1px)",
            "theme(spacing.4)",
            "fit-content(20rem)",
            "spin(1px)",
            "env()",
            "var()",
            "var(x)",
            "var(--)",
            "var(--a b)",
            "var(--a!b)",
            "env(a b)",
            "round(10px)",
        ] {
            assert!(!is_length(value), "{value}");
        }
        let deep = format!("calc({}1px{})", "(".repeat(90_000), ")".repeat(90_000));
        assert!(!is_length(&deep));
    }
}
