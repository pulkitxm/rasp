pub mod suspicious;
::biome_analyze::declare_category! { pub Lint { kind : Lint , language : :: biome_json_syntax :: JsonLanguage , groups : [self :: suspicious :: Suspicious ,] } }
