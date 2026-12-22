use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &[
        "mkdir",
        "makedirs",
        "mkdir_p",
        "mkpath",
        "remove",
        "delete",
        "unlink",
        "remove_file",
        "rm",
        "rmdir",
        "safe_unlink",
        "remove_dir",
        "remove_entry",
        "remove_entry_secure",
        "rm_f",
        "rm_rf",
    ],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    ..CopDef::new("Lint/NonAtomicFileOperation")
};
