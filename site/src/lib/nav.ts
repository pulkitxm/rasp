import { commandGroups, commandGuides } from "../data/commands";
import { reference } from "../data/site";
import { hasPage } from "./pages";

export type NavItem = { href: string; label: string; section?: string };
export type NavGroup = { title: string; items: NavItem[] };

const whenBuilt = (item: NavItem) => (hasPage(item.href) ? [item] : []);

export const docsNav: NavGroup[] = [
  {
    title: "Start",
    items: [
      { href: "/docs/start/", label: "Start here" },
      { href: "/docs/overview/", label: "What is rasp" },
      { href: "/docs/", label: "Getting started" },
      { href: "/docs/examples/", label: "Use rasp in your project" },
      { href: "/docs/functions/", label: "What rasp can do" },
      { href: "/docs/how/", label: "How rasp works" },
      { href: "/docs/switching/", label: "Switch to rasp" },
      { href: "/docs/roadmap/", label: "Roadmap" },
    ],
  },
  {
    title: "Set up a project",
    items: [
      { href: "/docs/configuration/", label: "Configuration" },
      { href: "/docs/maintaining-config/", label: "Keeping config healthy" },
      { href: "/docs/raspignore/", label: ".raspignore" },
      { href: "/docs/languages/", label: "Languages" },
      { href: "/docs/monorepos/", label: "Monorepos" },
      { href: "/docs/agents/", label: "Coding agents" },
      ...whenBuilt({ href: "/docs/skills/", label: "Skills" }),
    ],
  },
  {
    title: "Run it by itself",
    items: [
      { href: "/docs/hooks/", label: "Git hooks" },
      { href: "/docs/pipelines/", label: "Pipelines" },
      { href: "/docs/local-ci/", label: "Local CI" },
      { href: "/docs/ci/", label: "Hosted CI" },
      ...whenBuilt({ href: "/docs/deployments/", label: "Deployments" }),
    ],
  },
  {
    title: "Check more",
    items: [
      { href: "/docs/deadcode/", label: "Dead code" },
      { href: "/docs/doctor/", label: "Project health" },
      { href: "/docs/audit/", label: "Web audits" },
      { href: "/docs/env/", label: "Env validation" },
      { href: "/docs/schemas/", label: "Schema validation" },
    ],
  },
  {
    title: "Translations",
    items: [
      { href: "/docs/i18n/", label: "Check and translate" },
      { href: "/docs/i18n/nextjs/", label: "Translated Next.js apps" },
      { href: "/docs/i18n/texts/", label: "Texts, numbers and dates" },
      { href: "/docs/i18n/routing/", label: "Languages in the address" },
      { href: "/docs/i18n/next-intl/", label: "Move from next-intl" },
    ],
  },
  {
    title: "Background",
    items: [
      { href: "/docs/performance/", label: "Performance" },
      { href: "/research/", label: "Research" },
      { href: "/docs/licenses/", label: "Licenses" },
    ],
  },
  {
    title: "Commands",
    items: [
      { href: "/docs/commands/", label: "All commands" },
      ...[...commandGroups.map((group) => group.title), undefined].flatMap(
        (section) =>
          reference.commands
            .filter((command) => commandGuides[command.name]?.group === section)
            .map((command) => ({
              href: `/docs/commands/${command.name}/`,
              label: `rasp ${command.name}`,
              section: section ?? "Other",
            })),
      ),
    ],
  },
  {
    title: "Rules",
    items: [
      { href: "/docs/rules/", label: "All rules" },
      ...reference.rules.map((rule) => ({
        href: `/docs/rules/${rule.id}/`,
        label: rule.id,
      })),
    ],
  },
];
