use crate::found::Found;
use crate::script::Script;
use crate::words;

pub(super) fn backslashes(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["read"]) {
        let parsed = call.parsed();
        let takes_no_line = parsed.flag(&["t"]).is_some_and(|flag| {
            flag.joined == Some("0") || flag.value.is_some_and(|value| value.is("0"))
        });
        let is_open = call.args().iter().any(|arg| {
            arg.word
                .and_then(words::only_param)
                .is_some_and(words::is_every_element)
        });
        if let Some(name) = call.command()
            && !parsed.has(&["r"])
            && !is_open
            && !takes_no_line
        {
            found.add(
                2162,
                script.span(name.id),
                "read removes backslashes from its input, unless it has the option -r",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn read_without_r_loses_backslashes() {
        assert_eq!(
            places(2162, "bash", "read x; command read y"),
            ["1:1-1:5", "1:17-1:21"]
        );
        assert_eq!(
            places(2162, "bash", "read -r x; read -ra x; sudo read x"),
            [""; 0]
        );
    }
}
