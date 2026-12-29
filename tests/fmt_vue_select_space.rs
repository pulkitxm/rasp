#![cfg(feature = "js")]

#[path = "support/formatted.rs"]
mod formatted;

use formatted::formatted;

#[test]
fn a_space_beside_a_select_stays_on_its_line() {
    let page = |markup: &str| format!("<template>\n  <div>\n{markup}  </div>\n</template>\n");
    let select = "<select v-model=\"s\">\n      <option>b</option>\n    </select>";
    for (source, expected) in [
        (
            "<label>Size</label> <select v-model=\"s\"><option>b</option></select> <i>x</i>",
            format!("    <label>Size</label> {select} <i>x</i>\n"),
        ),
        (
            "<label>Size</label>\n<select v-model=\"s\"><option>b</option></select>",
            format!("    <label>Size</label>\n    {select}\n"),
        ),
        (
            "a<br> <select v-model=\"s\"><option>b</option></select>",
            format!("    a<br />\n    {select}\n"),
        ),
    ] {
        let source = format!("<template><div>{source}</div></template>\n");
        let expected = page(&expected);
        assert_eq!(formatted("a.vue", &source), expected);
        assert_eq!(formatted("a.vue", &expected), expected);
    }
}
