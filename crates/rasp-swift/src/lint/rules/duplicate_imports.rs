use std::ops::Range;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    CodeBlockItemSyntax, IfConfigClauseSyntax, ImportDeclSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("duplicate_imports", check);

const REASON: &str = "Imports should be unique";

struct Import<'a> {
    node: ImportDeclSyntax<'a>,
    path: Vec<&'a str>,
    clauses: Vec<u32>,
}

impl<'a> Import<'a> {
    fn new(node: ImportDeclSyntax<'a>) -> Self {
        let mut clauses: Vec<u32> = node
            .ancestors()
            .filter(|ancestor| ancestor.is::<IfConfigClauseSyntax<'_>>())
            .map(|clause| clause.id())
            .collect();
        clauses.reverse();
        Self {
            node,
            path: node.path().iter().map(|part| part.name().text()).collect(),
            clauses,
        }
    }

    fn is_part_of(&self, other: &Self) -> bool {
        self.path.len() > other.path.len()
            && self.path.starts_with(&other.path)
            && self.node.attributes().is_empty()
            && !is_separate_submodule(&self.path)
    }

    fn shares_scope_with(&self, other: &Self) -> bool {
        self.clauses.is_empty() || self.clauses.first() == other.clauses.first()
    }

    fn is_replaced_by(&self, other: &Self) -> bool {
        let words = |import: &Self| {
            let attributes = import.node.attributes().trimmed_description();
            (attributes, import.node.modifiers().trimmed_description())
        };
        let kind = |import: &Self| {
            let specifier = import.node.import_kind_specifier();
            specifier.map(|kind| kind.text())
        };
        let has_no_words = self.node.attributes().is_empty() && self.node.modifiers().is_empty();
        self.clauses.starts_with(&other.clauses)
            && (has_no_words || words(self) == words(other))
            && (kind(other).is_none() || self.path == other.path && kind(self) == kind(other))
    }
}

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let imports: Vec<_> = file
        .nodes::<ImportDeclSyntax<'_>>()
        .map(Import::new)
        .collect();
    for (index, import) in imports.iter().enumerate() {
        let duplicated: Vec<_> = imports
            .iter()
            .enumerate()
            .filter(|(other_index, other)| {
                import.shares_scope_with(other)
                    && (*other_index < index && import.path == other.path
                        || import.is_part_of(other))
            })
            .map(|(_, other)| other)
            .collect();
        if duplicated.is_empty() {
            continue;
        }
        let position = import.node.start_position();
        report.at(position, REASON);
        let end = import.node.end_position();
        if duplicated.iter().any(|other| import.is_replaced_by(other))
            && file.comments_between(position, end).is_empty()
        {
            report.edit(position, removal(file, import.node), "");
        }
    }
}

fn removal(file: &File<'_>, node: ImportDeclSyntax<'_>) -> Range<usize> {
    let start = node.start_position();
    let semicolon = node
        .parent()
        .and_then(|parent| parent.as_::<CodeBlockItemSyntax<'_>>())
        .and_then(|item| item.semicolon());
    let end = semicolon.map_or_else(
        || node.end_position(),
        |semicolon| semicolon.end_position_before_trailing_trivia(),
    );
    let (Some(before), Some(after)) = (file.source.get(..start), file.source.get(end..)) else {
        return start..start;
    };
    let is_blank = |character: char| matches!(character, ' ' | '\t');
    let line_start = before.trim_end_matches(is_blank);
    let rest = after.trim_start_matches(is_blank);
    let rest_start = file.source.len() - rest.len();
    let starts_line = line_start.is_empty() || line_start.ends_with('\n');
    if !starts_line {
        return start..if semicolon.is_some() { rest_start } else { end };
    }
    if rest.starts_with('\n') {
        let next = file.source.len() - rest.trim_start().len();
        let next_line = file.source[..next]
            .rfind('\n')
            .map_or(next, |index| index + 1);
        let is_followed_by_code = file.comments_between(next, next + 1).is_empty();
        let end = if is_followed_by_code {
            next_line
        } else {
            rest_start + 1
        };
        return line_start.len()..end;
    }
    if rest.is_empty() {
        return line_start.trim_end_matches('\n').len()..rest_start;
    }
    start..rest_start
}

fn is_separate_submodule(path: &[&str]) -> bool {
    let [module, submodule] = path else {
        return false;
    };
    let submodules: &[&str] = match *module {
        "AGL" => &["Context", "GLM", "Macro", "Renderers"],
        "AddressBook" => &[
            "ABActions",
            "ABPeoplePicker",
            "ABPeoplePickerView",
            "ABPersonPicker",
            "ABPersonPickerDelegate",
            "ABPersonView",
        ],
        "AppKit" => &[
            "NSNibConnector",
            "NSNibControlConnector",
            "NSNibOutletConnector",
        ],
        "AudioToolbox" => &["AUCocoaUIView", "AudioUnitCarbonView", "DefaultAudioOutput"],
        "AudioUnit" => &["AUCocoaUIView", "AudioUnitCarbonView"],
        "CoreAudio" => &["AudioServerPlugIn"],
        "CoreData" => &["CloudKit"],
        "CoreFoundation" => &["CFPlugInCOM"],
        "CoreImage" => &["CIFilterBuiltins"],
        "CoreMediaIO" => &["CMIOHardwarePlugIn", "CMIOSampleBuffer"],
        "CoreVideo" => &["CVHostTime"],
        "DirectoryService" => &["DirServicesCustom"],
        "ForceFeedback" => &["IOForceFeedbackLib"],
        "Foundation" => &["NSDebug"],
        "GSS" => &["krb5"],
        "IOKit" => &[
            "ata",
            "audio",
            "avc",
            "firewire",
            "graphics",
            "hid",
            "hidsystem",
            "i2c",
            "kext",
            "ndrvsupport",
            "network",
            "ps",
            "pwr_mgt",
            "sbp2",
            "scsi",
            "serial",
            "storage",
            "stream",
            "usb",
            "video",
        ],
        "Kerberos" => &["CredentialsCache2", "locate_plugin", "preauth_plugin"],
        "LDAP" => &["lber"],
        "NetFS" => &["NetFSPlugin", "NetFSUtil"],
        "Network" => &["FoundationExtension"],
        "OpenGL" => &["Ext", "GL", "GL3", "GLU", "IOSurface", "Macro"],
        "SceneKit" => &["ModelIO"],
        "Security" => &[
            "AuthSession",
            "AuthorizationPlugin",
            "CodeSigning",
            "SecAsn1Coder",
            "SecAsn1Templates",
            "SecKey",
            "SecRandom",
            "SecureDownload",
            "SecureTransport",
            "eisl",
        ],
        "SecurityFoundation" => &["SFAuthorization"],
        "SystemConfiguration" => &[
            "CaptiveNetwork",
            "DHCPClientPreferences",
            "SCDynamicStoreCopyDHCPInfo",
        ],
        _ => return false,
    };
    submodules.contains(submodule)
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "duplicate_imports";

    #[test]
    fn keeps_imports_that_add_something() {
        for source in [
            "import A\n@testable import A\n",
            "#if X\nimport A\n#endif\nimport A\n",
            "import struct A.B\nimport class A.B\n",
            "import A\nimport A // why\n",
        ] {
            assert_eq!(positions(RULE, "", source).len(), 1);
            assert_eq!(fixed(RULE, "", source), source);
        }
    }

    #[test]
    fn keeps_the_comments_after_a_removed_import() {
        assert_eq!(
            fixed(RULE, "", "import A\nimport A\n\n/// Doc\nlet a = 1\n"),
            "import A\n\n/// Doc\nlet a = 1\n"
        );
    }

    #[test]
    fn removes_one_of_several_imports_on_a_line() {
        assert_eq!(
            fixed(RULE, "", "import A; import A; import B"),
            "import A; import B"
        );
    }

    #[test]
    fn allows_submodules_that_need_their_own_import() {
        assert!(positions(RULE, "", "import IOKit\nimport IOKit.hid").is_empty());
        assert_eq!(
            positions(RULE, "", "import IOKit\nimport IOKit.other"),
            [(2, Some(1))]
        );
    }
}
