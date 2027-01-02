pub mod a11y;
pub mod correctness;
pub mod performance;
pub mod security;
::biome_analyze::declare_category! { pub Lint { kind : Lint , language : :: biome_html_syntax :: HtmlLanguage , groups : [self :: a11y :: A11y ,self :: correctness :: Correctness ,self :: performance :: Performance ,self :: security :: Security ,] } }
