use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;

fn official() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RASP_PARITY_TERRAFORM") {
        return Some(PathBuf::from(path));
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "RASP_PARITY_TERRAFORM must point at the official terraform binary in CI"
    );
    None
}

const FILES: &[(&str, &str)] = &[
    (
        "main.tf",
        "terraform {\nrequired_version=\">= 1.5\"\n}\n\nresource \"aws_s3_bucket\" \"logs\" {\nbucket=\"demo-logs\"\n  tags = {\n  team=\"platform\"\n  environment = \"dev\"\n}\n}\n\nvariable \"region\" {\n    type=string\n    default    = \"eu-west-1\"\n}\n",
    ),
    (
        "modules/net/outputs.tf",
        "output \"id\" {\n value=aws_vpc.main.id\n  description=\"the vpc\"\n}\n",
    ),
    ("dev.tfvars", "region=\"us-east-1\"\nreplicas    =   3\n"),
    (
        "tests/aws/data.tfmock.hcl",
        "mock_data \"aws_ami\" {\ndefaults={\nid=\"ami-1\"\n}\n}\n",
    ),
    (
        "find.tfquery.hcl",
        "list \"aws_instance\" \"all\" {\nprovider=aws\n}\n",
    ),
    (
        "tests/main.tftest.hcl",
        "run \"plan\" {\ncommand=plan\n  assert {\n  condition=var.region!=\"\"\n  error_message=\"region\"\n  }\n}\n",
    ),
    (
        "tests/aws.tfmock.hcl",
        "mock_resource \"aws_s3_bucket\" {\ndefaults={\n  arn=\"arn:aws:s3:::name\"\n}\n}\n",
    ),
    (
        "find.tfquery.hcl",
        "list \"aws_instance\" \"all\" {\nprovider=aws\n}\n",
    ),
];

fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    _ = Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .unwrap();
    for (rel, text) in FILES {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    (dir, root)
}

fn rasp(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(args)
        .current_dir(root)
        .env("RASP_OFFLINE", "1")
        .env("RASP_TOOLS_DIR", root.join("no-tools"))
        .output()
        .unwrap()
}

#[test]
fn fmt_matches_terraform_fmt() {
    let Some(terraform) = official() else {
        return;
    };
    let (_expected_dir, expected) = project();
    let status = Command::new(&terraform)
        .args(["fmt", "-recursive"])
        .current_dir(&expected)
        .status()
        .unwrap();
    assert!(status.success(), "terraform fmt failed");
    let (_dir, root) = project();
    let output = rasp(&root, &["fmt", "."]);
    assert!(
        output.status.success(),
        "rasp fmt failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    for (rel, original) in FILES {
        let got = std::fs::read_to_string(root.join(rel)).unwrap();
        assert_ne!(got, *original, "{rel} was reformatted");
        assert_eq!(
            got,
            std::fs::read_to_string(expected.join(rel)).unwrap(),
            "{rel} differs from terraform fmt"
        );
    }
    let output = rasp(&root, &["fmt", "--check", "."]);
    assert!(
        output.status.success(),
        "rasp failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

const SNIPPETS: &[&str] = &[
    "a=1\nlong_name=[1,2 ,3] # one\nb = 2 # two\n\nc = {\nx=1, y : 2\n}\n",
    "a = foo([{\nb = 1\n}, {\nc = 1\n}\n])\nb = [[[\n1\n]], [2\n]]\n",
    "a = x ?-1:foo( 1,2 ... )\nb = (a+b)*!c-d%2\nc = d [ 0 ] . e . *\n",
    "a = [for k,v in {x=-1}:k if v]\nb = {for k,v in y:k=>-v...}\nc = [for x in in[1] : x]\n",
    "a = \"${var.x}\"\nb = \"${foo(\n1\n)}\"\nc = \"x${ {a=1} }%{ if in }y%{ endif }\"\n",
    "a = \"${<<EOT\n${x}\nEOT\n}\"\nb = <<-EOT\n  ${ {a=1,\nb=2} }\n  EOT\nccc = 1\n",
    "b {\nc {\na = <<A\n${foo({\nx = [\n1\n]\n})}\nA\nb = 1\n}\n}\n",
    "variable a {\ntype = \"list\"\n}\nvariable \"b\" { type = map }\nvariable \"c\" { type = \"any\" }\n",
    "a = \"\u{65e5}\u{672c}\" # x\nbbb = \"e\u{301}\" # y\n",
    "a=1\r\nbb=2 # c\r\n/* x\n y */ c = 3\r\n",
    "resource \"a\\u0041\" b {}\nresource \"x\" \"y\" { a=1 }\n",
    "a = 1 /* x */\nbbb = 1 # y\nc = /* z */ -1\n",
];

#[test]
fn fmt_adds_no_final_newline_that_terraform_fmt_leaves_out() {
    let Some(terraform) = official() else {
        return;
    };
    let cases = [
        ("empty.tf", "", ""),
        ("clean.tf", "a = 1", "a = 1"),
        ("untidy.tf", "a=1\nbb = 2", "a  = 1\nbb = 2"),
        ("blank.tf", "\n", "\n"),
        ("crlf.tf", "a=1\r\nb=2", "a = 1\r\nb = 2"),
    ];
    let write = |root: &Path| {
        for (rel, text, _) in cases {
            std::fs::write(root.join(rel), text).unwrap();
        }
    };
    let (_expected_dir, expected) = project();
    write(&expected);
    let status = Command::new(&terraform)
        .args(["fmt", "-recursive"])
        .current_dir(&expected)
        .status()
        .unwrap();
    assert!(status.success(), "terraform fmt failed");
    let (_dir, root) = project();
    write(&root);
    let output = rasp(&root, &["fmt", "."]);
    assert!(
        output.status.success(),
        "rasp fmt failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    for (rel, _, want) in cases {
        for (tool, dir) in [("terraform fmt", &expected), ("rasp fmt", &root)] {
            assert_eq!(
                std::fs::read_to_string(dir.join(rel)).unwrap(),
                want,
                "{tool} on {rel}"
            );
        }
    }
}

#[test]
fn snippets_match_terraform_fmt() {
    let Some(terraform) = official() else {
        return;
    };
    let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    for dir in &dirs {
        for (index, text) in SNIPPETS.iter().enumerate() {
            std::fs::write(dir.path().join(format!("{index}.tf")), text).unwrap();
        }
    }
    let status = Command::new(&terraform)
        .args(["fmt", "-list=false"])
        .current_dir(dirs[0].path())
        .status()
        .unwrap();
    assert!(status.success(), "terraform fmt failed");
    let output = rasp(dirs[1].path(), &["fmt", "."]);
    assert!(
        output.status.success(),
        "rasp fmt failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    for (index, text) in SNIPPETS.iter().enumerate() {
        let name = format!("{index}.tf");
        assert_eq!(
            std::fs::read_to_string(dirs[1].path().join(&name)).unwrap(),
            std::fs::read_to_string(dirs[0].path().join(&name)).unwrap(),
            "{text}"
        );
    }
}

#[test]
fn code_that_terraform_fmt_breaks_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let text = "resource /* why */ \"x\" \"%s\" {\n  a = b[null]\n}\n";
    std::fs::write(dir.path().join("main.tf"), text).unwrap();
    let output = rasp(dir.path(), &["fmt", "--check", "."]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let Some(terraform) = official() else {
        return;
    };
    _ = Command::new(&terraform)
        .args(["fmt", "-list=false"])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.path().join("main.tf")).unwrap(),
        "resource \"x\" {\n  a = b[]\n}\n",
        "terraform fmt no longer deletes code, so this difference can go"
    );
}

#[test]
fn a_file_with_a_syntax_error_is_reported_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let text = "resource \"x\"   \"y\" {\n";
    std::fs::write(dir.path().join("broken.tf"), text).unwrap();
    let output = rasp(dir.path(), &["fmt", "broken.tf"]);
    assert!(!output.status.success(), "syntax errors fail");
    let shown = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(shown.contains("1:20: "), "{shown}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("broken.tf")).unwrap(),
        text
    );
}

#[test]
fn formatting_does_not_ask_hashicorp_for_a_newer_version() {
    let Some(terraform) = official() else {
        return;
    };
    let (_dir, root) = project();
    let home = tempfile::tempdir().unwrap();
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", proxy.local_addr().unwrap());
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache"])
        .current_dir(&root)
        .env("RASP_TERRAFORM", terraform)
        .env("HOME", home.path())
        .env("APPDATA", home.path())
        .env("HTTPS_PROXY", &address)
        .env("https_proxy", &address)
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .env_remove("CHECKPOINT_DISABLE")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    proxy.set_nonblocking(true).unwrap();
    assert!(proxy.accept().is_err(), "terraform opened a connection");
    for folder in [".terraform.d", "terraform.d"] {
        assert!(!home.path().join(folder).exists(), "{folder}");
    }
}
