# EditorConfig: a comment can follow a section header

Prettier 3.10.3 ignores a whole `.editorconfig` when a comment follows a section header, as in `[*.md] # docs`. rasp reads the section and leaves out the comment.
