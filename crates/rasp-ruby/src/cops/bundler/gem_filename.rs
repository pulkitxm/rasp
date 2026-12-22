use crate::cop::{Cop, CopDef, Cx};

pub static COP: CopDef = CopDef {
    make: |_| Box::new(GemFilename),
    ..CopDef::new("Bundler/GemFilename")
};

struct GemFilename;

impl<'a> Cop<'a> for GemFilename {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let path = cx.path();
        let name = path.rsplit('/').next().unwrap_or_default();
        let problem = match (cx.style(), name) {
            ("Gemfile", "gems.rb") => "`gems.rb` file was found but `Gemfile` is required",
            ("Gemfile", "gems.locked") => {
                "Expected a `Gemfile.lock` with `Gemfile` but found `gems.locked` file"
            }
            ("gems.rb", "Gemfile") => "`Gemfile` was found but `gems.rb` file is required",
            ("gems.rb", "Gemfile.lock") => {
                "Expected a `gems.locked` file with `gems.rb` but found `Gemfile.lock`"
            }
            _ => return,
        };
        cx.offense(cx.range(0, 0), format!("{problem} (file path: {path})."));
    }
}
