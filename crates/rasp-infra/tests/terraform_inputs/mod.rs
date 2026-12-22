type Input = (&'static str, &'static str, String);

fn times(size: usize, one: impl Fn(usize) -> String) -> String {
    let mut text = String::new();
    let mut index = 0;
    while text.len() < size {
        text.push_str(&one(index));
        index += 1;
    }
    text
}

fn long(size: usize) -> Vec<Input> {
    let hcl = |name, text| (name, "main.tf", text);
    vec![
        hcl(
            "blocks",
            times(size, |at| {
                format!("resource \"a_b\" \"c{at}\" {{\n  d = {at}\n}}\n")
            }),
        ),
        hcl(
            "variables",
            times(size, |at| format!("variable \"v{at}\" {{}}\n")),
        ),
        hcl(
            "annotations",
            times(size, |at| {
                format!("# tflint-ignore: terraform_unused_declarations\nvariable \"v{at}\" {{}}\n")
            }),
        ),
        hcl(
            "locals",
            format!(
                "locals {{\n{}}}\n",
                times(size, |at| format!("  l{at} = local.l{}\n", at + 1))
            ),
        ),
        hcl(
            "references in one value",
            format!(
                "locals {{\n  a = [{}]\n}}\n",
                times(size, |at| format!("var.a{at}, "))
            ),
        ),
        hcl(
            "steps in one value",
            format!(
                "locals {{\n  a = var.a{}\n}}\n",
                times(size, |_| ".0".to_owned())
            ),
        ),
        hcl(
            "findings on one line",
            format!(
                "locals {{\n  a = [{}]\n}}\n",
                times(size, |_| "\"é\", \"${var.a}\", ".to_owned())
            ),
        ),
        hcl(
            "faults on one line",
            format!("a = [{}]\n", times(size, |_| "\"\\q\", ".to_owned())),
        ),
    ]
}

fn damaged(size: usize) -> Vec<Input> {
    let hcl = |name, text| (name, "main.tf", text);
    vec![
        hcl(
            "open comments",
            format!("a = {}\n", times(size, |_| "/*/ ".to_owned())),
        ),
        hcl("comments", times(size, |_| "# é\n/* a */\n".to_owned())),
        hcl(
            "heredocs",
            times(size, |at| {
                format!("a{at} = <<-E\n  ${{<<E\n${{b}}\nE\n}}\n  E\n")
            }),
        ),
        hcl(
            "a heredoc",
            format!("a = <<E\n{}E\n", times(size, |_| "  ${a} E x\n".to_owned())),
        ),
        hcl("open brackets", times(size, |_| "a = [{(\n".to_owned())),
        hcl("closed brackets", times(size, |_| "a = ]})\n".to_owned())),
        hcl("open strings", times(size, |_| "a = \"${\n".to_owned())),
        hcl(
            "arguments",
            format!(
                "module \"m\" {{\n  source = \"./m\"\n{}}}\n",
                times(size, |at| format!("  x{at} = {at}\n"))
            ),
        ),
    ]
}

fn evaluated(size: usize) -> Vec<Input> {
    let hcl = |name, text| (name, "main.tf", text);
    let call = "module \"m\" {\n  source = \"./m\"\n  count  = length(";
    vec![
        hcl(
            "module calls",
            times(size, |at| {
                format!("module \"m{at}\" {{\n  source = \"./m\"\n  x = var.x\n  count = 1\n}}\n")
            }) + "variable \"x\" {}\n",
        ),
        hcl(
            "faulty module calls",
            times(size >> 4, |at| {
                format!("module \"m{at}\" {{\n  source = \"./m\"\n  count = local.none\n}}\n")
            }),
        ),
        hcl(
            "a long name beside short ones",
            format!(
                "{} = 1\n{}",
                "n".repeat(size >> 6),
                times(size, |at| format!("a{at} = 1\n"))
            ),
        ),
        hcl(
            "patterns",
            format!(
                "{call}regexall(\"([a-z]*[a-z]*)*1|a\", \"{}\"))\n}}\n",
                "a".repeat(size.min(60_000))
            ),
        ),
        hcl(
            "nested loops",
            format!(
                "locals {{\n  t = split(\",\", \"1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30\")\n{}}}\n",
                times(size, |at| format!(
                    "  l{at} = [for a in local.t : [for b in local.t : [for c in local.t : [for d in local.t : [for e in local.t : a]]]]]\n"
                ))
            ) + &format!(
                "{call}[{}])\n}}\n",
                times(size >> 4, |at| format!("local.l{at}, "))
            ),
        ),
    ]
}

fn json(size: usize) -> Vec<Input> {
    let json = |name, text| (name, "main.tf.json", text);
    vec![
        json(
            "members",
            format!(
                "{{\"locals\": {{{}\"z\": 1}}}}",
                times(size, |at| format!("\"a{at}\": {at}, "))
            ),
        ),
        json(
            "values on one line",
            format!(
                "{{\"locals\": {{{}\"z\": 1}}}}",
                times(size, |at| format!("\"a{at}\": \"\\n${{var.a.0}}é\", "))
            ),
        ),
        json(
            "faulty text",
            format!("{{\"a\": [{}1]}}", times(size, |_| "\"\\q\", ".to_owned())),
        ),
        json("open lists", times(size, |_| "[{\"a\":".to_owned())),
        json(
            "open names",
            format!("{{{}", times(size, |_| "{\"a\" ".to_owned())),
        ),
    ]
}

pub(crate) fn hostile(size: usize) -> Vec<Input> {
    [long(size), damaged(size), evaluated(size), json(size)].concat()
}
