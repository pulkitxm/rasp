use super::Rule;
use crate::lint::calls::calls_without_message;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("xctfail_message", check);

const REASON: &str = "An XCTFail call should include a description of the assertion";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in calls_without_message(file, "XCTFail") {
        report.at(call.start_position(), REASON);
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "xctfail_message";

    #[test]
    fn empty_messages_have_many_spellings() {
        assert_marked(
            RULE,
            "",
            "↓XCTFail(#\"\"#)\n↓XCTFail(\"\"\"\n\n\"\"\")\n↓XCTFail {}",
        );
    }

    #[test]
    fn other_arguments_are_messages() {
        assert_marked(
            RULE,
            "",
            "XCTFail(\"\\(a)\")\nXCTFail(\"\", file: a)\nXCTFail((\"\"))",
        );
        assert_marked(RULE, "", "XCTest.XCTFail()");
    }
}
