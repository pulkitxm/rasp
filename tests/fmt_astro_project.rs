#![cfg(feature = "js")]

use std::path::Path;
use std::process::Command;

const PAGE: &str = "<p>Total:<span class=\"price price--large price--discount\" data-currency=\"EUR\">{price}</span>.</p>\n";
const HTML: &str = "<p>
  Total:<span class=\"price price--large price--discount\" data-currency=\"EUR\"
    >{price}</span
  >.
</p>
";
const JSX: &str = "<p>
  Total:
  <span class=\"price price--large price--discount\" data-currency=\"EUR\">
    {price}
  </span>
  .
</p>
";

const OLD: (&str, &str) = (
    "package.json",
    "{ \"dependencies\": { \"astro\": \"^5.0.0\" } }\n",
);
const NEW: (&str, &str) = (
    "package.json",
    "{ \"dependencies\": { \"astro\": \"^7.0.0\" } }\n",
);

fn write(root: &Path, name: &str, text: &str) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap_or(root))
        .unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
}

fn formatted(files: &[(&str, &str)]) -> String {
    formatted_page(PAGE, files)
}

fn formatted_page(source: &str, files: &[(&str, &str)]) -> String {
    let project = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let page = "site/src/pages/my page.astro";
    write(project.path(), page, source);
    for (name, text) in files {
        write(project.path(), name, text);
    }
    let run = || {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", page])
            .env("NO_COLOR", "1")
            .current_dir(project.path())
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(output.status.success(), "{files:?}");
        assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{files:?}");
        std::fs::read_to_string(project.path().join(page)).unwrap_or_else(|error| panic!("{error}"))
    };
    let first = run();
    assert_eq!(run(), first, "second run");
    first
}

#[test]
fn the_astro_version_of_the_project_decides_which_white_space_counts() {
    let manifest =
        |range: &str| format!("{{ \"devDependencies\": {{ \"astro\": \"{range}\" }} }}\n");
    for (range, expected) in [
        ("^4.16.0", HTML),
        ("6.1.0", HTML),
        ("^5.0.0 || ^6.0.0 || ^7.0.0", HTML),
        ("^7.5.3", JSX),
        ("latest", JSX),
    ] {
        assert_eq!(
            formatted(&[("package.json", &manifest(range))]),
            expected,
            "{range}"
        );
    }
    assert_eq!(formatted(&[]), JSX);
    assert_eq!(
        formatted(&[
            ("package.json", &manifest("^5.0.0")),
            ("site/package.json", &manifest("^7.0.0")),
        ]),
        JSX,
        "the nearest project"
    );
}

#[test]
fn compress_html_of_the_astro_config_comes_first() {
    let config = |value: &str| format!("export default {{\n  compressHTML: {value},\n}};\n");
    assert_eq!(
        formatted(&[NEW, ("site/astro.config.mjs", &config("true"))]),
        HTML
    );
    assert_eq!(
        formatted(&[NEW, ("site/astro.config.ts", &config("false"))]),
        HTML
    );
    assert_eq!(
        formatted(&[OLD, ("site/astro.config.mjs", &config("'jsx'"))]),
        JSX
    );
    assert_eq!(
        formatted(&[OLD, ("site/astro.config.mjs", "export default {};\n")]),
        HTML
    );
}

#[test]
fn the_option_of_the_formatter_comes_before_the_project() {
    assert_eq!(
        formatted(&[OLD, ("rasp.toml", "[fmt]\nastro_compress_html = \"jsx\"\n")]),
        JSX
    );
    assert_eq!(
        formatted(&[OLD, (".prettierrc", "{ \"astroCompressHTML\": \"jsx\" }\n")]),
        JSX
    );
    assert_eq!(
        formatted(&[NEW, (".prettierrc", "{ \"astroCompressHTML\": true }\n")]),
        HTML
    );
    assert_eq!(
        formatted(&[NEW, (".prettierrc", "{ \"astroCompressHTML\": false }\n")]),
        HTML
    );
}

#[test]
fn an_older_project_keeps_the_brackets_its_compiler_needs() {
    for (source, expected) in [
        ("{ok && (<b/><i/>)}\n", "{ok && (<b /><i />)}\n"),
        ("{ok && (<b/> <i/>)}\n", "{ok && (<b /> <i />)}\n"),
        (
            "{ok ? (<b/><i/>) : <u/>}\n",
            "{ok ? (<b /><i />) : <u />}\n",
        ),
        (
            "{ok ? (<first-long-element-name/><second-long-element-name/>) : <third-long-element/>}\n",
            "{ok ? (\n  <first-long-element-name /><second-long-element-name />\n) : (\n  <third-long-element />\n)}\n",
        ),
        (
            "{list.map((x) => (<li>x</li><li>y</li>))}\n",
            "{list.map((x) => (\n  <li>x</li>\n  <li>y</li>\n))}\n",
        ),
        ("<p>{(<>x</>)}</p>\n", "<p>{(<>x</>)}</p>\n"),
        ("<p>{ <>x</> }</p>\n", "<p>{(<>x</>)}</p>\n"),
        ("<p>{<>x</>}</p>\n", "<p>{<>x</>}</p>\n"),
        ("<p>{ok && (<>x</>)}</p>\n", "<p>{ok && <>x</>}</p>\n"),
        ("<p>{ok && (<b>x</b>)}</p>\n", "<p>{ok && <b>x</b>}</p>\n"),
    ] {
        assert_eq!(formatted_page(source, &[OLD]), expected, "{source}");
    }
    let table = |row: &str| {
        format!("<table>\n  <tr>\n    <td>1</td>\n  </tr>\n  {row}\n</table>\n<i>1</i>\n")
    };
    let row = "<tr>\n      <td>2</td>\n    </tr>";
    let grouped = table(&format!("{{ok && (\n    {row}\n  )}}"));
    for source in [
        "{ok && (<tr><td>2</td></tr>)}",
        "{ok && <tr><td>2</td></tr> }",
    ] {
        assert_eq!(formatted_page(&table(source), &[OLD]), grouped, "{source}");
    }
    assert_eq!(
        formatted_page(&table("{list.map((x) => (<tr><td>2</td></tr>))}"), &[OLD]),
        table("{list.map((x) => <tr>\n    <td>2</td>\n  </tr>)}")
    );
}

#[test]
fn a_fragment_gets_no_white_space_at_its_sides_in_an_older_project() {
    let source = "<p>x<><Price currency={currency} discount={discount}>the price of the whole order</Price></>y</p>\n";
    let expected = "<p>
  x<><Price currency={currency} discount={discount}
      >the price of the whole order</Price
    ></>y
</p>
";
    assert_eq!(formatted_page(source, &[OLD]), expected);
}

fn frontmatter(code: &str) -> String {
    format!("---\n{code}\nconst title = 'x'\n---\n\n<p>{{title}}</p>\n")
}

fn formatted_frontmatter(code: &str, project: (&str, &str)) -> String {
    let page = formatted_page(&frontmatter(code), &[project]);
    page.strip_prefix("---\n")
        .and_then(|page| page.split_once("\nconst title = \"x\";\n---\n"))
        .map_or_else(|| panic!("{page}"), |(code, _)| code.to_owned())
}

#[test]
fn an_export_that_the_older_compiler_cuts_when_it_wraps_stays_as_written() {
    for (code, wrapped) in [
        (
            "export type Props = Omit<HTMLAttributes<'button'>, 'type' | 'onclick' | 'aria-label'>",
            "export type Props = Omit<\n  HTMLAttributes<\"button\">,\n  \"type\" | \"onclick\" | \"aria-label\"\n>;",
        ),
        (
            "export type Kind = 'information' | 'confirmation' | 'warning' | 'error' | 'progress' | 'success' | 'neutral'",
            "export type Kind =\n  | \"information\"\n  | \"confirmation\"\n  | \"warning\"\n  | \"error\"\n  | \"progress\"\n  | \"success\"\n  | \"neutral\";",
        ),
        (
            "export const path = Astro.url.pathname.startsWith('/documentation') ? '/documentation' : '/'",
            "export const path = Astro.url.pathname.startsWith(\"/documentation\")\n  ? \"/documentation\"\n  : \"/\";",
        ),
        (
            "// the sizes it's shown in\nexport const sizes = [320, 480, 640, 768, 1024, 1280, 1440, 1600, 1920, 2560, 3840] as const",
            "// the sizes it's shown in\nexport const sizes = [\n  320, 480, 640, 768, 1024, 1280, 1440, 1600, 1920, 2560, 3840,\n] as const;",
        ),
    ] {
        assert_eq!(formatted_frontmatter(code, OLD), code);
        assert_eq!(formatted_frontmatter(code, NEW), wrapped);
    }
}

#[test]
fn an_export_that_the_older_compiler_reads_whole_is_formatted() {
    for (code, expected) in [
        (
            "export  const prerender = true",
            "export const prerender = true;",
        ),
        (
            "export type Kind = 'a'|'b'",
            "export type Kind = \"a\" | \"b\";",
        ),
        (
            "export const getStaticPaths = (async () => { return [{ params: { slug: 'a' } }] }) satisfies GetStaticPaths",
            "export const getStaticPaths = (async () => {\n  return [{ params: { slug: \"a\" } }];\n}) satisfies GetStaticPaths;",
        ),
        (
            "export async function getStaticPaths({ paginate }: { paginate: PaginateFunction }): Promise<Result<A, B>> { return a }",
            "export async function getStaticPaths({\n  paginate,\n}: {\n  paginate: PaginateFunction;\n}): Promise<Result<A, B>> {\n  return a;\n}",
        ),
        (
            "export interface Props extends Omit<HTMLAttributes<'button'>, 'type' | 'onclick'>, Shared { a: 1 }",
            "export interface Props\n  extends Omit<HTMLAttributes<\"button\">, \"type\" | \"onclick\">, Shared {\n  a: 1;\n}",
        ),
        (
            "export const site = { title: 'The title of the site', url: 'https://example.com', lang: 'en' }",
            "export const site = {\n  title: \"The title of the site\",\n  url: \"https://example.com\",\n  lang: \"en\",\n};",
        ),
        (
            "export type Kind =\n  | 'a'\n  | 'b'",
            "export type Kind = \"a\" | \"b\";",
        ),
    ] {
        assert_eq!(formatted_frontmatter(code, OLD), expected);
    }
}

#[test]
fn an_export_from_another_module_stays_on_one_line_in_an_older_project() {
    let code = "export { getStaticPaths, somethingElseOfTheModule, prerender as isPrerendered } from './shared'";
    assert_eq!(formatted_frontmatter(code, OLD), code);
    assert_eq!(
        formatted_frontmatter("export {a,b} from './shared'", OLD),
        "export { a, b } from \"./shared\";"
    );
}

#[test]
fn a_decorator_before_an_export_is_kept() {
    for project in [OLD, NEW] {
        assert_eq!(
            formatted_frontmatter("@dec export class A { b = 1 }", project),
            "@dec\nexport class A {\n  b = 1;\n}"
        );
    }
}

#[test]
fn an_export_in_a_namespace_is_formatted_with_the_namespace() {
    let code = "export namespace N { export type Props = Omit<HTMLAttributes<'button'>, 'type' | 'onclick' | 'aria-label'> }";
    assert_eq!(
        formatted_frontmatter(code, OLD),
        "export namespace N {\n  export type Props = Omit<\n    HTMLAttributes<\"button\">,\n    \"type\" | \"onclick\" | \"aria-label\"\n  >;\n}"
    );
}

#[test]
fn a_workspace_catalog_gives_the_astro_version() {
    let files = [
        (
            "pnpm-workspace.yaml",
            "packages:\n  - site\ncatalog:\n  astro: ^5.0.0\n",
        ),
        (
            "site/package.json",
            "{ \"dependencies\": { \"astro\": \"catalog:\" } }\n",
        ),
        (
            "other/package.json",
            "{ \"dependencies\": { \"astro\": \"^7.0.0\" } }\n",
        ),
    ];
    let page = "<p>{a && (<b>1</b> <i>2</i>)}</p>\n";
    let project = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    for (path, text) in files {
        write(project.path(), path, text);
    }
    write(project.path(), "site/a.astro", page);
    write(project.path(), "other/a.astro", page);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .arg("fmt")
        .current_dir(project.path())
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(output.status.success());
    let read = |path: &str| {
        std::fs::read_to_string(project.path().join(path)).unwrap_or_else(|error| panic!("{error}"))
    };
    assert_ne!(read("site/a.astro"), read("other/a.astro"));
    assert!(read("site/a.astro").contains("(<b>1</b> <i>2</i>)"));
}

#[test]
fn an_end_tag_that_takes_in_the_next_element_is_an_error() {
    let project = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    let page = "<p>\n  <b>a</b\n  <Icon name=\"right\" />\n</p>\n";
    write(project.path(), "a.astro", page);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "a.astro"])
        .env("NO_COLOR", "1")
        .current_dir(project.path())
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    let message = String::from_utf8_lossy(&output.stdout);
    assert!(!output.status.success(), "{message}");
    assert!(message.contains("expected `>`"), "{message}");
    let after = std::fs::read_to_string(project.path().join("a.astro"));
    assert_eq!(after.unwrap_or_else(|error| panic!("{error}")), page);
}

#[test]
fn markup_in_brackets_with_more_after_it_stays_as_written() {
    for project in [OLD, NEW] {
        for code in [
            "(<b>x</b>) || other",
            "(<b>x</b> /* note */)",
            "(<b>x</b>) /* note */",
            "(/* a */ <b>x</b> /* b */)",
        ] {
            let page = format!("<p>\n  {{{code}}}\n</p>\n");
            let printed = formatted_page(&page, &[project]);
            assert!(printed.contains(&format!("{{{code}}}")), "{printed}");
        }
    }
}

#[test]
fn a_space_beside_markup_becomes_brackets_in_an_older_project() {
    for (code, expected) in [
        ("<>x</> ", "(<>x</>)"),
        (" <b>x</b><i>y</i> ", "(<b>x</b><i>y</i>)"),
        (" <Card /><Card /> ", "(<Card /><Card />)"),
        (" <b>x</b> ", "<b>x</b>"),
    ] {
        assert_eq!(
            formatted_page(&format!("<div>{{{code}}}</div>\n"), &[OLD]),
            format!("<div>{{{expected}}}</div>\n")
        );
    }
    let code = "{\n  <b>x</b><i>y</i> || z}";
    let printed = formatted_page(&format!("<p>{code}</p>\n"), &[OLD]);
    assert!(printed.contains(code), "{printed}");
}

#[test]
fn a_line_comment_does_not_move_to_the_end_in_an_older_project() {
    for code in ["(total // c\n)", "ok && (<b>x</b> // c\n)", "a// c\n / 2"] {
        let printed = formatted_page(&format!("<p>{{{code}}}</p>\n"), &[OLD]);
        assert!(printed.contains(&format!("{{{code}}}")), "{printed}");
    }
}

#[test]
fn a_space_between_elements_in_code_stays_a_space() {
    let page = "<ul>{ok && <CardWithALongName title=\"the first\" /> <CardWithALongName title=\"the second\" />}</ul>\n";
    let expected = "<ul>
  {ok && (
    <CardWithALongName title=\"the first\" /> <CardWithALongName title=\"the second\" />
  )}
</ul>
";
    assert_eq!(formatted_page(page, &[NEW]), expected);
}

#[test]
fn an_export_that_would_take_in_the_next_statement_stays_as_written() {
    let next = "const { t } = Astro.props;";
    let kept = format!("export const loaders = [\n  () => import('./a.astro')\n];\n{next}");
    assert_eq!(formatted_frontmatter(&kept, OLD), kept);
    assert_eq!(
        formatted_frontmatter(&kept, NEW),
        format!("export const loaders = [() => import(\"./a.astro\")];\n{next}")
    );
}

#[test]
fn a_named_catalog_gives_its_own_version() {
    let site = |range: &str| format!("{{ \"dependencies\": {{ \"astro\": \"{range}\" }} }}\n");
    let workspace = "packages: [site]\ncatalog:\n  astro: ^5.0.0\ncatalogs:\n  new:\n    astro: ^7.0.0\n  old:\n    astro: ^6.0.0\n";
    for (range, expected) in [
        ("catalog:", HTML),
        ("catalog:new", JSX),
        ("catalog:old", HTML),
        ("catalog:other", JSX),
    ] {
        assert_eq!(
            formatted(&[
                ("site/package.json", &site(range)),
                ("pnpm-workspace.yaml", workspace),
            ]),
            expected,
            "{range}"
        );
    }
    assert_eq!(
        formatted(&[("site/package.json", &site("latest")), OLD]),
        JSX
    );
}

#[test]
fn an_export_after_a_comment_is_formatted() {
    for comment in ["// note", "/** note */", "/*\n * note\n */"] {
        assert_eq!(
            formatted_frontmatter(&format!("{comment}\nexport const f = (b)  => c"), OLD),
            format!("{comment}\nexport const f = (b) => c;")
        );
    }
}

#[test]
fn a_catalog_beside_a_pnpm_workspace_without_one_is_found() {
    assert_eq!(
        formatted(&[
            (
                "site/package.json",
                "{ \"dependencies\": { \"astro\": \"catalog:\" } }\n",
            ),
            (
                "package.json",
                "\u{feff}{ \"catalog\": { \"astro\": \"^5.0.0\" } }\n",
            ),
            ("pnpm-workspace.yaml", "packages: [site]\n"),
        ]),
        HTML
    );
}

#[test]
fn no_line_break_is_added_inside_a_pre_of_an_expression() {
    for (page, expected) in [
        ("{ok && <pre>one\ntwo</pre>}\n", None),
        ("<pre>\none\ntwo</pre>\n", None),
        (
            "{ok && <div><pre>one\ntwo</pre></div>}\n",
            Some("{ok && <div>\n  <pre>one\ntwo</pre>\n</div>}\n"),
        ),
    ] {
        assert_eq!(formatted_page(page, &[OLD]), expected.unwrap_or(page));
    }
}

#[test]
fn text_after_markup_in_an_expression_stays_as_written() {
    let page = "<p>\n  {\n    <textarea>\n  a\n  </textarea> foo\n  }\n</p>\n";
    assert_eq!(formatted_page(page, &[NEW]), page);
}

#[test]
fn a_comment_of_an_attribute_stays_in_its_attribute() {
    for page in [
        "<Card a={/* c */ b}>Hello {name}</Card>\n",
        "<Button a={1 /* c */}>\n  <b>x</b> Close\n</Button>\n",
        "<Button\n  onClick={() => {\n    // close the menu\n    close();\n  }}\n>\n  <Icon name=\"x\" />\n  Close\n</Button>\n",
        "<my-el title={/* c */ b}>Hello {name}</my-el>\n",
        "<Fragment slot={/* c */ b}>Hello {name}</Fragment>\n",
    ] {
        assert_eq!(formatted_page(page, &[NEW]), page);
    }
}

#[test]
fn a_style_beside_defined_variables_stays_on_one_line_for_an_older_compiler() {
    let style = "color: red;background:url(\'image.png\');border: 1px solid;margin: 0 auto";
    let page = format!("<p style=\"{style}\"></p>\n<style define:vars={{{{ a }}}}></style>\n");
    let old = formatted_page(&page, &[OLD]);
    assert!(old.contains(&format!("style=\"{style}\"")), "{old}");
    let alone = formatted_page(&format!("<p style=\"{style}\"></p>\n"), &[OLD]);
    assert!(alone.contains("    color: red;\n"), "{alone}");
}

#[test]
fn a_space_that_a_component_drops_is_not_printed_as_an_expression() {
    for (page, expected) in [
        ("<Card>\n  {a} {b}\n</Card>\n", None),
        (
            "<Card>{first_long_name_of_a_value_of_the_page} {second_long_name_of_a_value_of_the_page}</Card>\n",
            Some(
                "<Card>\n  {first_long_name_of_a_value_of_the_page}\n  {second_long_name_of_a_value_of_the_page}\n</Card>\n",
            ),
        ),
        (
            "<p>{first_long_name_of_a_value_of_the_page} {second_long_name_of_a_value_of_the_page}</p>\n",
            Some(
                "<p>\n  {first_long_name_of_a_value_of_the_page}{\" \"}\n  {second_long_name_of_a_value_of_the_page}\n</p>\n",
            ),
        ),
        (
            "<Card>\n  {first_long_name_of_a_value_of_the_page}{\" \"}\n  {second_long_name_of_a_value_of_the_page}\n</Card>\n",
            None,
        ),
    ] {
        assert_eq!(formatted_page(page, &[NEW]), expected.unwrap_or(page));
    }
}

#[test]
fn the_last_text_of_a_page_keeps_its_line_break_or_none() {
    for page in [
        "<b>x</b>\nc\n",
        "<Card />longer\n",
        "<Card />longer\n<style>\n  a {\n    b: c;\n  }\n</style>\n",
        "<Card />\n,\n",
    ] {
        assert_eq!(formatted_page(page, &[NEW]), page);
    }
}

#[test]
fn a_fragment_with_a_quote_keeps_its_end_on_a_line_of_its_own() {
    let page = "{a && <>\n  it's\n</>}\n<p><>\n it's\n</></p>\n";
    let expected = "{a && (\n  <>\n    it's\n  </>\n)}\n<p><> it's </></p>\n";
    assert_eq!(formatted_page(page, &[OLD]), expected);
    assert_eq!(
        formatted_page(page, &[NEW]),
        "{a && <>it's</>}\n<p>\n  <>it's</>\n</p>\n"
    );
}

#[test]
fn markup_on_a_line_after_a_quote_in_a_fragment_is_not_joined_to_it() {
    let page = "{a && <>\n  it's\n long <Foo/>   {b} y\n</>}\n";
    let expected = "{a && (\n  <>\n  it's\n long <Foo/>   {b} y\n</>\n)}\n";
    assert_eq!(formatted_page(page, &[OLD]), expected);
    assert_eq!(
        formatted_page(page, &[NEW]),
        "{a && (\n  <>\n    it's long <Foo /> {b} y\n  </>\n)}\n"
    );
}

#[test]
fn a_component_keeps_the_spaces_it_renders() {
    for (page, expected) in [
        (
            "<p>a<Card> <b>b</b></Card></p>\n",
            "<p>\n  a\n  <Card>\n    {\" \"}\n    <b>b</b>\n  </Card>\n</p>\n",
        ),
        (
            "<Card> {\" \"}<ul></ul>{a}</Card>\n",
            "<Card>\n  {\" \"}\n  <ul></ul>\n  {a}\n</Card>\n",
        ),
        ("<Card> {\" \"} </Card>\n", "<Card>\n  {\" \"}\n</Card>\n"),
        (
            "<Card>{a}{\" \"}{b}</Card>\n",
            "<Card>\n  {a}{\" \"}{b}\n</Card>\n",
        ),
        (
            "<Card>t<!--c--> </Card>\n",
            "<Card>t<!--c-->{\" \"}</Card>\n",
        ),
    ] {
        assert_eq!(formatted_page(page, &[NEW]), expected);
        assert_eq!(formatted_page(expected, &[NEW]), expected);
    }
}

#[test]
fn a_space_between_named_slots_makes_no_default_slot() {
    for (page, expected) in [
        (
            "<Card><b slot=\"x\">a</b> </Card>\n",
            "<Card>\n  <b slot=\"x\">a</b>\n</Card>\n",
        ),
        (
            "<Card>{/*c*/}<b slot=\"x\">a</b> </Card>\n",
            "<Card>\n  {/*c*/}\n  <b slot=\"x\">a</b>\n</Card>\n",
        ),
        (
            "<Card><b slot=\"x\">a</b> <!--c--> <i slot=\"y\">b</i></Card>\n",
            "<Card>\n  <b slot=\"x\">a</b> <!--c--> <i slot=\"y\">b</i>\n</Card>\n",
        ),
        (
            "<Card><b slot=\"x\">a</b>{\" \"}<i slot=\"y\">b</i></Card>\n",
            "<Card>\n  <b slot=\"x\">a</b>{\" \"}<i slot=\"y\">b</i>\n</Card>\n",
        ),
    ] {
        assert_eq!(formatted_page(page, &[NEW]), expected);
    }
}

#[test]
fn a_written_space_beside_a_comment_stays_an_expression() {
    for (page, expected) in [
        ("<p>{a}{\" \"}<!--c--></p>\n", "<p>{a}{\" \"}<!--c--></p>\n"),
        (
            "<p>x<b>t\n<!--c-->u</b></p>\n",
            "<p>\n  x<b>t<!--c-->u</b>\n</p>\n",
        ),
        (
            "<p>x<b><!--c--> {a}</b></p>\n",
            "<p>\n  x<b><!--c--> {a}</b>\n</p>\n",
        ),
    ] {
        assert_eq!(formatted_page(page, &[NEW]), expected);
    }
}

#[test]
fn text_with_a_quote_before_the_first_tag_keeps_its_lines() {
    let page = "it's\n  <b>x</b>  {a}\n";
    assert_eq!(formatted_page(page, &[OLD]), page);
    assert_eq!(formatted_page(page, &[NEW]), "it's\n<b>x</b> {a}\n");
    for (page, expected) in [
        ("<p>x</p>\nit's\n late\n", "<p>x</p>\nit's late\n"),
        ("its\n  {a}\n", "its\n{a}\n"),
        (
            "{a && <>it's\nlate</>}\n",
            "{a && (\n  <>it's\nlate</>\n)}\n",
        ),
    ] {
        assert_eq!(formatted_page(page, &[OLD]), expected);
    }
}

#[test]
fn markup_in_an_expression_of_a_pre_keeps_its_white_space() {
    for page in [
        "<pre>{list.map((x) => <b>  {x}\n</b>)}</pre>\n",
        "<pre>{a && <>  b\n  c </>}</pre>\n",
    ] {
        assert_eq!(formatted_page(page, &[OLD]), page);
        assert_eq!(formatted_page(page, &[NEW]), page);
    }
}

#[test]
fn a_run_of_comments_between_two_texts_gets_no_space() {
    assert_eq!(
        formatted_page("<Card>t<!--c-->\n<!--d-->a</Card>\n", &[NEW]),
        "<Card>t<!--c-->\n  <!--d-->a</Card>\n"
    );
    assert_eq!(
        formatted_page("<Card> <!--c-->t</Card>\n", &[NEW]),
        "<Card>\n  {\" \"}\n  <!--c-->t</Card>\n"
    );
}

#[test]
fn a_no_break_space_in_a_component_stays() {
    for (page, expected) in [
        ("<Card>{a}\u{a0}{b}</Card>\n", "<Card>{a}\u{a0}{b}</Card>\n"),
        ("<Card>\u{a0}</Card>\n", "<Card>\u{a0}</Card>\n"),
        (
            "<Card>{a}{\" \"}\u{a0}</Card>\n",
            "<Card>{a}{\" \"}\u{a0}</Card>\n",
        ),
    ] {
        assert_eq!(formatted_page(page, &[NEW]), expected);
    }
}

#[test]
fn elements_that_are_no_components_and_empty_slots_print_as_before() {
    for (page, expected) in [
        (
            "<my-card>{a}{\" \"}{b}</my-card>\n",
            "<my-card>\n  {a} {b}\n</my-card>\n",
        ),
        ("<A.B>{a} {b}</A.B>\n", "<A.B>\n  {a} {b}\n</A.B>\n"),
        (
            "<Card><b slot>a</b> </Card>\n",
            "<Card>\n  <b slot>a</b>{\" \"}\n</Card>\n",
        ),
        (
            "<Card><b slot={x}>a</b> </Card>\n",
            "<Card>\n  <b slot={x}>a</b>\n</Card>\n",
        ),
    ] {
        assert_eq!(formatted_page(page, &[NEW]), expected);
    }
}

#[test]
fn a_quote_in_a_nested_fragment_and_a_comment_after_a_quote_keep_their_lines() {
    for (page, expected) in [
        (
            "{a && <>{b && <>it's</>}\n<b>x</b></>}\n",
            "{a && (\n  <>{b && <>it's</>}\n<b>x</b></>\n)}\n",
        ),
        (
            "{a && <>it's <!--c--> {b}\n</>}\n",
            "{a && (\n  <>it's <!--c--> {b}\n</>\n)}\n",
        ),
        ("it's {a}  <!--c--> {b}\n", "it's {a}  <!--c--> {b}\n"),
        (
            "{a && <>\n  \"late\"   and\n  {b}\n</>}\n",
            "{a && (\n  <>\n    \"late\" and\n    {b}\n  </>\n)}\n",
        ),
    ] {
        assert_eq!(formatted_page(page, &[OLD]), expected);
    }
}

#[test]
fn a_comment_beside_the_name_of_a_tag_stays() {
    for page in [
        "</* c */p>x</p>\n",
        "</* c */ p class=\"a\">x</p>\n",
        "<p>x</ /* c */ p>\n",
        "<p>x</p /* c */>\n",
        "<p>x</p // c\n>\n",
        "<//c\np>x</p>\n",
        "<//Fragment\n  set:html={t}\n/>\n",
        "</* c */>x</>\n",
        "{t && </* c */p>x</p>}\n",
        "<img /* c */ />\n",
    ] {
        assert_eq!(formatted_page(page, &[NEW]), page);
    }
}

#[test]
fn a_style_in_an_expression_keeps_its_spaces() {
    assert_eq!(
        formatted_page(
            "<p>x{t && <b><style>a{b:c}</style> <i>u</i></b>}</p>\n",
            &[NEW]
        ),
        "<p>\n  x\n  {t && (\n    <b>\n      <style>\n        a {\n          b: c;\n        }\n      </style>{\" \"}\n      <i>u</i>\n    </b>\n  )}\n</p>\n"
    );
}

#[test]
fn a_space_beside_a_script_or_style_the_compiler_moves_is_dropped() {
    for (page, expected) in [
        (
            "<p>x<b> <script>f()</script></b>y</p>\n",
            "<p>\n  x\n  <b>\n    <script>\n      f();\n    </script>\n  </b>\n  y\n</p>\n",
        ),
        (
            "<Card><b>x</b> <script>f()</script></Card>\n",
            "<Card>\n  <b>x</b>\n  <script>\n    f();\n  </script>\n</Card>\n",
        ),
        (
            "<Card><style>a{b:c}</style> </Card>\n",
            "<Card>\n  <style>\n    a {\n      b: c;\n    }\n  </style>\n</Card>\n",
        ),
        (
            "<Card><b>x</b> <script is:inline>f()</script></Card>\n",
            "<Card>\n  <b>x</b>{\" \"}\n  <script is:inline>\n    f();\n  </script>\n</Card>\n",
        ),
    ] {
        assert_eq!(formatted_page(page, &[NEW]), expected);
    }
}

#[test]
fn a_slotted_element_as_written_makes_no_default_slot() {
    for (page, expected) in [
        (
            "<Card></* c */b slot=\"x\">a</b> </Card>\n",
            "<Card>\n  </* c */b slot=\"x\">a</b>\n</Card>\n",
        ),
        (
            "<Card><pre slot=\"x\">a</pre> </Card>\n",
            "<Card>\n  <pre slot=\"x\">a</pre>\n</Card>\n",
        ),
    ] {
        assert_eq!(formatted_page(page, &[NEW]), expected);
    }
}

#[test]
fn a_line_comment_between_attributes_keeps_its_line() {
    for page in [
        "<Card\n  // c\n  a={b}\n/>\n",
        "<p\n  class=\"a\"\n  // c\n>\n  x\n</p>\n",
    ] {
        assert_eq!(formatted_page(page, &[NEW]), page);
    }
}

#[test]
fn a_bracket_in_a_comment_of_an_end_tag_is_refused() {
    let page = "<p>x</p // a>b\n>\n";
    let project = tempfile::tempdir().unwrap_or_else(|error| panic!("{error}"));
    write(project.path(), NEW.0, NEW.1);
    write(project.path(), "a.astro", page);
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "a.astro"])
        .current_dir(project.path())
        .output()
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(!output.status.success());
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(shown.contains("after the name of an end tag"), "{shown}");
    let kept = std::fs::read_to_string(project.path().join("a.astro"));
    assert_eq!(kept.unwrap_or_else(|error| panic!("{error}")), page);
}

#[test]
fn deep_fragments_and_long_words_take_no_time() {
    let deep = format!("{}y{}\n", "{a && <>x ".repeat(60), "</>}".repeat(60));
    let wide = format!("<>{}</>\n", "\"\"".repeat(60_000));
    for page in [deep, wide] {
        let started = std::time::Instant::now();
        assert!(formatted_page(&page, &[OLD]).len() >= page.len() / 2);
        assert!(started.elapsed().as_secs() < 30);
    }
}

#[test]
fn a_line_whose_end_tag_shows_as_text_keeps_its_page() {
    for page in ["<>it's</>\n<>{a}</>\n", "<>it's</>\n{a}\n"] {
        assert_eq!(formatted_page(page, &[OLD]), page);
    }
}
