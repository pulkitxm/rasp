use std::process::Command;

fn lint(source: &str, args: &[&str]) -> (String, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.js");
    std::fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["lint", "--format", "concise"])
        .args(args)
        .current_dir(dir.path())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    (said, std::fs::read_to_string(path).unwrap())
}

const NEEDED: &[&str] = &[
    "export function a(list) { for (const x of [...list]) list.remove(x); }\n",
    "export function a(list) { for (const x of [...list]) { if (x) list.splice(list.indexOf(x), 1); } }\n",
    "export function a(set) { for (const x of [...set]) set.delete(x); }\n",
    "export function a(node) { for (const x of [...node.children]) node.append(x); }\n",
    "export function a(node) { for (const x of [...node.childNodes]) x.remove(); }\n",
    "export function a(self) { for (const f of [...self.listeners]) f(self); }\n",
    "export function a(list) { for (const x of [...list]) list.length -= x; }\n",
    "export function a(list) { for (const x of [...list]) list[x] = 1; }\n",
    "export function a(list) { for (const x of [...list]) [list[x]] = [1]; }\n",
    "export function a(list) { for (const x of [...list]) delete list[x]; }\n",
    "export function a(list) { for (const x of [...list]) list[x]++; }\n",
    "export function a(list, tag) { for (const x of [...list]) tag`${x}`; }\n",
    "export function a(list, Tag) { for (const x of [...list]) new Tag(x); }\n",
    "export function* a(list) { for (const x of [...list]) yield x; }\n",
    "export async function a(list) { for (const x of [...list]) await x; }\n",
    "export async function a(list) { for await (const x of [...list]) console.log(x); }\n",
    "const out = [];\nexport function a(list) { for (const x of [...list]) out.push(x); }\na(out);\n",
    "export function a(get) { const out = []; const list = get(out); for (const x of [...list]) out.push(x); }\n",
    "export function a(list, console) { for (const x of [...list]) console.log(x); }\n",
];

const USELESS: &[&str] = &[
    "export function a(list) { for (const x of [...list]) console.log(x); }\n",
    "export function a(list) { let sum = 0; for (const x of [...list]) sum += Math.abs(x); return sum; }\n",
    "export function a(list) { for (const x of [...list]) if (x) return x; }\n",
    "export function a(list) { const out = []; for (const x of [...list]) out.push(x); return out; }\n",
    "export function a(map) { for (const x of [...Object.keys(map)]) map.remove(x); }\n",
    "export function a() { const list = new Set([1]); const out = new Set(); for (const x of [...list]) out.add(x); return out; }\n",
];

#[test]
fn a_copy_stays_where_the_body_can_change_what_it_runs_over() {
    for source in NEEDED {
        let (said, left) = lint(source, &[]);
        assert!(!said.contains("no-useless-spread"), "{source}{said}");
        assert_eq!(left, *source);
        let (_, left) = lint(source, &["--fix", "--unsafe-fixes"]);
        assert!(left.contains("of [..."), "{left}");
    }
}

#[test]
fn a_copy_that_nothing_can_change_is_still_useless() {
    for source in USELESS {
        let (said, _) = lint(source, &[]);
        assert!(said.contains("no-useless-spread"), "{source}{said}");
    }
}
