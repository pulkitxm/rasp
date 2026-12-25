use super::{COUNTED_BLOCK, LineIndex};
use crate::generate::Random;

fn old_position(index: &LineIndex, text: &str, offset: usize) -> (usize, usize) {
    let line = index.line_of(offset);
    let start = index.starts[line];
    let column = text
        .get(start..offset)
        .map_or(1, |prefix| prefix.chars().count() + 1);
    (line + 1, column)
}

#[test]
fn positions_are_the_old_ones() {
    let long = "x".repeat(COUNTED_BLOCK - 1);
    let wide = "\u{65e5}".repeat(COUNTED_BLOCK >> 1);
    let short = [
        "a",
        "\t",
        " ",
        "\u{e9}",
        "\u{65e5}",
        "\u{1f980}",
        "\r",
        "\n",
        "\r\n",
        "\u{feff}",
    ];
    let mixed = [short.as_slice(), &[&long, &wide]].concat();
    let mut later_blocks = 0;
    for seed in 0..20_000 {
        let random = &mut Random::new(seed);
        let pieces = if seed % 8 == 0 {
            &mixed
        } else {
            short.as_slice()
        };
        let text = random.text(pieces, 40);
        let index = LineIndex::new(&text);
        for _ in 0..12 {
            let offset = random.below(text.len() + 3);
            let old = old_position(&index, &text, offset);
            assert_eq!(index.position(&text, offset), old, "seed {seed}: {offset}");
            later_blocks += usize::from(old.1 > COUNTED_BLOCK);
        }
    }
    assert!(later_blocks > 1_000, "{later_blocks}");
}
