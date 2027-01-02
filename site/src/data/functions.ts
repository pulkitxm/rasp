import { parity } from "./fmt";
import { repoUrl, version } from "./site";
import { results as sweeps } from "./sweeps";
import { runners, speed, toolName } from "./wide";

export type State = "stable" | "new" | "planned";

type Entry = {
  name: string;
  command?: string;
  href?: string;
  since?: string;
  against?: string;
  tests?: string[];
  prettier?: (keyof typeof parity.againstPrettier)[];
  sweep?: string;
  timed?: [string, string][];
};

export type Proof = { text: string; href: string };

const runner = runners[0];
const official = (tool: string) => `${toolName(tool)} ${runner.tools[tool]}`;
const first = "0.1.4";

export const areas: { title: string; entries: Entry[] }[] = [
  {
    title: "Check and format",
    entries: [
      {
        name: "Secrets, merge conflicts, invisible characters, debug calls, blanks and broken JSON or TOML",
        command: "rasp check",
        since: first,
        against: "its own rules",
        tests: ["check_cli", "never_falsely_clean"],
      },
      {
        name: "Repair what the native rules find",
        command: "rasp check --fix",
        href: "/docs/commands/check/#what-a-fix-leaves-alone",
        since: first,
        against: "its own rules",
        tests: ["check_fix_hostile", "check_fix_values"],
      },
      {
        name: "List the native rules",
        command: "rasp rules",
        since: first,
        against: "its own rules",
        tests: ["native_rules", "rule_ids"],
      },
      {
        name: "Explain one of them",
        command: "rasp explain",
        since: first,
        against: "its own rules",
        tests: ["native_rules", "rule_ids"],
      },
      {
        name: "Format JavaScript and TypeScript",
        command: "rasp fmt",
        since: first,
        against: official("prettier"),
        prettier: ["javascript", "typescript"],
        tests: ["prettier_parity"],
        timed: [["fmt-prettier", "prettier"]],
      },
      {
        name: "Format in the style of Biome, under a biome.json",
        command: "rasp fmt",
        since: first,
        against: official("biome"),
        tests: ["prettier_parity"],
        timed: [["fmt-biome", "biome"]],
      },
      {
        name: "Format CSS, SCSS and Less",
        command: "rasp fmt",
        since: first,
        against: official("prettier"),
        prettier: ["css", "scss", "less"],
        tests: ["prettier_parity"],
        sweep: "docs-css",
      },
      {
        name: "Format HTML, Vue, Astro and Svelte",
        command: "rasp fmt",
        since: first,
        against: `${official("prettier")} and its plugins`,
        prettier: ["html", "vue"],
        tests: ["prettier_parity", "astro_parity", "svelte_parity"],
        sweep: "js",
      },
      {
        name: "Format JSON, YAML, GraphQL and Markdown",
        command: "rasp fmt",
        since: first,
        against: official("prettier"),
        prettier: ["json", "yaml", "graphql", "markdown"],
        tests: ["prettier_parity"],
      },
      {
        name: "Format Python",
        command: "rasp fmt",
        since: first,
        against: `${official("ruff")} format`,
        tests: ["ruff_parity"],
        sweep: "python",
        timed: [["fmt-ruff", "ruff"]],
      },
      {
        name: "Format Go",
        command: "rasp fmt",
        since: first,
        against: official("gofmt"),
        tests: ["go_parity"],
        timed: [["fmt-go", "gofmt"]],
      },
      {
        name: "Format Rust",
        command: "rasp fmt",
        since: first,
        against: official("rustfmt"),
        tests: ["rustfmt_parity"],
        sweep: "native",
        timed: [["fmt-rust", "rustfmt"]],
      },
      {
        name: "Format Swift",
        command: "rasp fmt",
        since: first,
        against: "swift-format",
        tests: ["swift_parity"],
        sweep: "native",
      },
      {
        name: "Format Java",
        command: "rasp fmt",
        since: first,
        against: official("google-java-format"),
        tests: ["java_format_parity"],
        sweep: "jvm",
        timed: [["fmt-java", "google-java-format"]],
      },
      {
        name: "Format Kotlin",
        command: "rasp fmt",
        since: first,
        against: official("ktlint"),
        tests: ["kotlin_parity"],
        sweep: "jvm",
        timed: [["fmt-kotlin", "ktlint"]],
      },
      {
        name: "Format Dart",
        command: "rasp fmt",
        since: first,
        against: `dart format ${runner.tools.dart}`,
        tests: ["dart_parity"],
        sweep: "native",
        timed: [["fmt-dart", "dart"]],
      },
      {
        name: "Format C, C++, CUDA and Objective-C++",
        command: "rasp fmt",
        since: first,
        against: official("clang-format"),
        tests: ["cfamily_parity"],
        sweep: "cfamily",
        timed: [["fmt-c", "clang-format"]],
      },
      {
        name: "Format PHP",
        command: "rasp fmt",
        since: first,
        against: official("mago"),
        tests: ["php_ruby_parity"],
        sweep: "ruby-php",
        timed: [["fmt-php", "mago"]],
      },
      {
        name: "Format Ruby",
        command: "rasp fmt",
        since: first,
        against: `${official("rubocop")}, layout rules`,
        tests: ["ruby_parity"],
        sweep: "ruby-php",
        timed: [["fmt-ruby", "rubocop"]],
      },
      {
        name: "Format shell scripts",
        command: "rasp fmt",
        since: first,
        against: official("shfmt"),
        tests: ["shell_parity"],
        timed: [["fmt-shell", "shfmt"]],
      },
      {
        name: "Format SQL",
        command: "rasp fmt",
        since: first,
        against: official("sqruff"),
        tests: ["sql_parity", "sql_safety"],
      },
      {
        name: "Format Terraform and Protocol Buffers",
        command: "rasp fmt",
        since: first,
        against: `terraform fmt ${runner.tools.terraform} and buf format`,
        tests: ["terraform_parity", "proto_parity"],
        timed: [["fmt-terraform", "terraform"]],
      },
      {
        name: "Find misspellings",
        command: "rasp spell",
        since: first,
        against: official("typos"),
        tests: ["spell_parity"],
        timed: [["spell", "typos"]],
      },
    ],
  },
  {
    title: "Lint",
    entries: [
      {
        name: "Lint JavaScript, TypeScript, Vue, Svelte and Astro",
        command: "rasp lint",
        since: first,
        against: official("oxlint"),
        tests: ["oxlint_parity"],
        timed: [
          ["lint-oxlint", "oxlint"],
          ["lint-eslint", "eslint"],
        ],
      },
      {
        name: "Lint JavaScript and TypeScript with rules from Biome",
        command: "rasp lint",
        href: "/docs/rules/#biome",
        since: "0.2.0",
        against: "Biome's own examples",
        tests: ["lint_biome_rules"],
      },
      {
        name: "Check CSS, HTML and JSON with rules from Biome",
        command: "rasp check",
        href: "/docs/rules/#css",
        since: "0.2.0",
        against: "Biome's own examples",
        tests: ["css_rules", "html_and_json_rules", "biome_examples"],
      },
      {
        name: "Lint Python",
        command: "rasp lint",
        since: first,
        against: `${official("ruff")} check`,
        tests: ["ruff_parity"],
        timed: [
          ["lint-ruff", "ruff"],
          ["lint-flake8", "flake8"],
        ],
      },
      {
        name: "Lint shell scripts",
        command: "rasp lint",
        since: first,
        against: official("shellcheck"),
        tests: ["shell_parity"],
        timed: [["lint-shell", "shellcheck"]],
      },
      {
        name: "Lint Dockerfiles",
        command: "rasp lint",
        since: first,
        against: official("hadolint"),
        tests: ["docker_parity"],
        timed: [["lint-docker", "hadolint"]],
      },
      {
        name: "Lint GitHub Actions workflows",
        command: "rasp lint",
        since: first,
        against: official("actionlint"),
        tests: ["actions_parity"],
        timed: [["lint-actions", "actionlint"]],
      },
      {
        name: "Lint Go",
        command: "rasp lint",
        since: first,
        against: "go vet and go mod tidy",
        tests: ["go_parity", "go_unchecked"],
      },
      {
        name: "Lint Rust",
        command: "rasp lint",
        since: first,
        against: "cargo clippy",
        tests: ["rust_parity", "rust_unchecked"],
      },
      {
        name: "Lint Swift",
        command: "rasp lint",
        since: first,
        against: official("swiftlint"),
        tests: ["swift_parity"],
        timed: [["lint-swift", "swiftlint"]],
      },
      {
        name: "Lint Java",
        command: "rasp lint",
        since: first,
        against: "Checkstyle and PMD",
        tests: ["java_lint_parity"],
      },
      {
        name: "Lint Kotlin",
        command: "rasp lint",
        since: first,
        against: official("ktlint"),
        tests: ["kotlin_parity"],
        timed: [["lint-kotlin", "ktlint"]],
      },
      {
        name: "Lint Dart",
        command: "rasp lint",
        since: first,
        against: "dart analyze",
        tests: ["dart_parity"],
      },
      {
        name: "Lint C and C++",
        command: "rasp lint",
        since: first,
        against: "clang-tidy",
        tests: ["cfamily_lint_parity"],
      },
      {
        name: "Lint PHP and Ruby",
        command: "rasp lint",
        since: first,
        against: `${official("mago")} and ${official("rubocop")}`,
        tests: ["php_ruby_parity", "ruby_parity"],
        timed: [
          ["lint-php", "mago"],
          ["lint-ruby", "rubocop"],
        ],
      },
      {
        name: "Lint SQL",
        command: "rasp lint",
        since: first,
        against: official("sqruff"),
        tests: ["sql_parity"],
        timed: [["lint-sql", "sqruff"]],
      },
      {
        name: "Lint Terraform and Protocol Buffers",
        command: "rasp lint",
        since: first,
        against: "tflint, buf lint and buf breaking",
        tests: ["tflint_parity", "proto_parity", "proto_breaking"],
      },
      {
        name: "Find dead links in Markdown",
        command: "rasp lint",
        href: "/docs/languages/#markdown-links",
        since: first,
        against: "lychee",
        tests: ["links_parity"],
      },
    ],
  },
  {
    title: "Look at a whole project",
    entries: [
      {
        name: "Unused files, exports and dependencies",
        command: "rasp deadcode",
        since: first,
        against: `${official("knip")}, ${official("vulture")}, deptry and cargo-machete`,
        tests: ["deadcode_parity", "deadcode_deptry"],
        timed: [
          ["deadcode-js", "knip"],
          ["deadcode-python", "vulture"],
        ],
      },
      {
        name: "A score for the health of a project",
        command: "rasp doctor",
        since: "0.1.5",
        against: "its own rule packs",
        tests: ["doctor_cli", "doctor_packs"],
      },
      {
        name: "Search file contents",
        command: "rasp grep",
        since: first,
        against: official("rg"),
        tests: ["grep_parity"],
        timed: [["grep", "rg"]],
      },
      {
        name: "Find files by name",
        command: "rasp files",
        since: first,
        against: official("fd"),
        tests: ["files_parity"],
        timed: [["files", "fd"]],
      },
      {
        name: "Count lines of code",
        command: "rasp loc",
        since: first,
        against: official("tokei"),
        tests: ["loc_parity"],
        timed: [["loc", "tokei"]],
      },
      {
        name: "The packages of a monorepo and what a change affects",
        command: "rasp workspaces",
        since: first,
        against: "the workspace files of nine tools",
        tests: ["workspace_graph"],
      },
      {
        name: "Create a package and add it to the workspace",
        command: "rasp new package",
        href: "/docs/commands/new/",
        since: first,
        against: "its own tests",
        tests: ["workspaces"],
      },
      {
        name: "Rules for what one package may import from another",
      },
    ],
  },
  {
    title: "Data, translations and web pages",
    entries: [
      {
        name: "Check .env files against a typed schema",
        command: "rasp env",
        since: first,
        against: "its own rules",
        tests: ["env_schema", "env_files"],
      },
      {
        name: "Validate JSON, YAML and TOML",
        command: "rasp schema validate",
        href: "/docs/schemas/",
        since: first,
        against: "JSON Schema",
        tests: ["schema_verdicts"],
      },
      { name: "Front matter of Markdown files checked against a schema" },
      { name: "Lint OpenAPI and AsyncAPI documents" },
      {
        name: "Keep translations complete and take strings out of code",
        command: "rasp i18n",
        since: first,
        against: "its own rules",
        tests: ["i18n_projects", "i18n_written_files"],
      },
      {
        name: "Hold a built site to budgets",
        command: "rasp audit web",
        href: "/docs/audit/",
        since: first,
        against: "Lighthouse, which it runs",
        tests: ["audit", "audit_sites"],
      },
      {
        name: "Repair what the web audit finds, in the source",
        command: "rasp audit web --fix",
        href: "/docs/audit/#fix",
        since: "0.1.7",
        against: "a second audit after each repair",
        tests: ["audit_fix"],
      },
    ],
  },
  {
    title: "Run it by itself",
    entries: [
      {
        name: "Git hooks on what is staged",
        command: "rasp hooks",
        since: first,
        against: "husky, lefthook, pre-commit and lint-staged",
        tests: ["hooks_git_states", "hooks_migrate_meaning"],
      },
      {
        name: "Tasks and pipelines with a cache",
        command: "rasp run",
        since: first,
        against: "its own tests",
        tests: ["pipeline_inputs", "pipeline_outputs"],
      },
      {
        name: "Show what a run would do, without running it",
        command: "rasp plan",
        since: first,
        against: "its own tests",
        tests: ["pipelines", "gates_and_scope"],
      },
      {
        name: "List the tasks and the pipelines",
        command: "rasp tasks",
        since: first,
        against: "its own tests",
        tests: ["config_schema", "tool_failures"],
      },
      {
        name: "Look at the caches or empty them",
        command: "rasp cache",
        since: first,
        against: "a run without a cache",
        tests: ["cache_honest/main", "cache_clean_together"],
      },
      {
        name: "Move the settings of other tools into rasp.toml",
        command: "rasp config migrate",
        href: "/docs/commands/config/",
        since: "0.1.5",
        against: "the files of the old tool",
        tests: ["config_migrate", "config_migrate_swift"],
      },
      {
        name: "CI on your own machine",
        command: "rasp ci",
        href: "/docs/local-ci/",
        since: "0.1.7",
        against: "GitHub Actions and GitLab CI files",
        tests: ["ci_import", "ci_hooks", "ci_record"],
      },
      {
        name: "Hosted CI with an action, a workflow and reports",
        command: "rasp init --ci github",
        href: "/docs/ci/",
        since: first,
        against: "a run of the action on every change",
      },
      {
        name: "Check what changed after every save",
        command: "rasp watch",
        since: "0.1.7",
        against: "the same commands run by hand",
        tests: ["watch/main"],
      },
      {
        name: "Findings and fixes in any editor",
        command: "rasp lsp",
        since: "0.1.7",
        against: "the Language Server Protocol",
        tests: ["lsp"],
      },
      {
        name: "Answers of rasp check kept in memory",
        command: "rasp daemon",
        since: "0.1.7",
        against: "the same run without it",
        tests: ["daemon"],
      },
      { name: "The daemon for rasp fmt, rasp lint and Windows" },
      {
        name: "Hooks and skills for coding agents",
        command: "rasp init --agents",
        href: "/docs/agents/",
        since: first,
        against: "the hook format of each agent",
        tests: ["agents"],
      },
      {
        name: "Tools for coding agents over MCP",
        command: "rasp mcp",
        since: first,
        against: "the Model Context Protocol",
        tests: ["agents", "mcp_unread"],
      },
      {
        name: "Licenses of rasp and of what is inside it",
        command: "rasp licenses",
        since: "0.1.7",
        against: "the notices of each part",
        tests: ["licenses_cli"],
      },
      {
        name: "Deploy with one command, check the live site and go back",
        command: "rasp deploy",
        href: "/docs/deployments/",
        since: "0.1.9",
        against: "a stand-in for wrangler and a local web server",
        tests: ["deploy", "task_servers"],
      },
    ],
  },
];

const order = (value: string) =>
  value
    .split(".")
    .reduce((sum, part) => sum * 1000 + Number.parseInt(part, 10), 0);

export const stateOf = (entry: Entry): State => {
  if (!entry.since) return "planned";
  return order(entry.since) >= order(version) ? "new" : "stable";
};

export const hrefOf = (entry: Entry) =>
  entry.href ??
  (entry.command
    ? `/docs/commands/${entry.command.split(" ")[1]}/`
    : undefined);

const names: Record<string, string> = {
  javascript: "JavaScript",
  typescript: "TypeScript",
  css: "CSS",
  scss: "SCSS",
  less: "Less",
  html: "HTML",
  vue: "Vue",
  json: "JSON",
  yaml: "YAML",
  graphql: "GraphQL",
  markdown: "Markdown",
};

export function proofOf(entry: Entry): Proof[] {
  const proofs: Proof[] = [];
  if (entry.prettier)
    proofs.push({
      text: `${entry.prettier
        .map(
          (language) =>
            `${names[language]} ${parity.againstPrettier[language].percent}%`,
        )
        .join(", ")} the same`,
      href: "/docs/commands/fmt/#what-it-replaces",
    });
  const sweep = sweeps.find((row) => row.id === entry.sweep);
  if (sweep?.differ)
    proofs.push({
      text: `${sweep.title} sweep: ${sweep.differ.repos.toLocaleString("en-US")} of ${sweep.differ.recorded.toLocaleString("en-US")} repositories differed`,
      href: sweep.source,
    });
  for (const test of entry.tests ?? [])
    proofs.push({
      text: test.replace(/\/.*/, "").replaceAll("_", " "),
      href: `${repoUrl}/blob/main/tests/${test}.rs`,
    });
  if (entry.command === "rasp init --ci github")
    proofs.push({
      text: "CI workflow",
      href: `${repoUrl}/blob/main/.github/workflows/ci.yml`,
    });
  for (const [name, tool] of entry.timed ?? []) {
    const rows = runner.comparisons.filter(
      (row) =>
        row.scope === "repo" &&
        row.case === name &&
        row.tool === tool &&
        row.speedup,
    );
    const cold = rows.find((row) => row.cache !== "warm")?.speedup;
    const warm = rows.find((row) => row.cache === "warm")?.speedup;
    if (cold)
      proofs.push({
        text: `${speed(cold)} the speed of ${toolName(tool)}${warm ? `, ${speed(warm)} on a second run` : ""}`,
        href: "/benchmarks/wide/",
      });
  }
  return proofs;
}

export const timing = {
  rasp: runner.rasp,
  repos: runner.repos.length,
};
