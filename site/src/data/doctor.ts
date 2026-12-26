import { resolve } from "node:path";
import { catalogue, latest } from "../../scripts/doctor-catalogue.mjs";
import { readPacks } from "../../scripts/doctor-packs.mjs";

const packsDir = resolve(
  process.cwd(),
  process.env.DOCTOR_PACKS_DIR ?? "../data/doctor/packs",
);

const ruffCategories: Record<string, string> = {
  S: "security",
  F: "correctness",
  B: "correctness",
  E: "correctness",
  PLE: "correctness",
  ASYNC: "correctness",
  BLE: "correctness",
  TRY: "correctness",
  RUF: "correctness",
  PERF: "performance",
  ARG: "dead-code",
  ERA: "dead-code",
};

function defaultCategory(id: string) {
  if (id === "ruff/ALL") return undefined;
  const prefix = /^ruff\/([A-Za-z]+)/.exec(id)?.[1] ?? "";
  return ruffCategories[prefix] ?? "maintainability";
}

const listed = catalogue(latest(readPacks(packsDir)));

export const doctor = {
  ...listed,
  rules: listed.rules.map((rule) => ({
    ...rule,
    category: rule.category ?? defaultCategory(rule.id),
  })),
};

export const categoryLabels: Record<string, string> = {
  security: "Security",
  correctness: "Correctness",
  "state-effects": "State and effects",
  accessibility: "Accessibility",
  performance: "Performance",
  architecture: "Architecture",
  maintainability: "Maintainability",
  "dead-code": "Dead code",
  uncategorized: "Other",
};

export const engineLabels: Record<string, string> = {
  oxlint: "oxlint rule",
  rasp: "rasp rule",
  deadcode: "dead code",
  ruff: "ruff rule",
  swiftlint: "SwiftLint rule",
  regex: "regex rule",
  pattern: "pattern rule",
};
