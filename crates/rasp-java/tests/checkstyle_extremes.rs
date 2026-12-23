use rasp_java::lint::checkstyle::project::{Config, Module};

#[test]
fn a_huge_tab_width_is_counted_without_overflow() {
    let rules = format!(
        r#"<module name="Checker">
  <property name="tabWidth" value="{}"/>
  <module name="LineLength"/>
</module>"#,
        usize::MAX
    );
    let config = Config::new(&Module::parse(&rules).unwrap()).unwrap();
    let found = config
        .check("A.java", "class A {\n\t\tint field;\n}\n")
        .unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found.first().map(|one| one.line), Some(2));
}
