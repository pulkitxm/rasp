import process from "node:process";
import { audit } from "./audit.mjs";

const [dist, runs] = [process.argv[2], Number(process.argv[3] ?? 50)];
let failed = 0;
for (let run = 1; run <= runs; run += 1) {
  const { faults } = await audit({ dist, only: ["firefox"] });
  const keyboard = faults.filter((fault) => fault.kind.startsWith("keyboard"));
  if (keyboard.length) failed += 1;
  console.log(
    `run ${run}: ${keyboard.length ? keyboard.map((fault) => fault.line).join(" | ") : "keyboard checks pass at 1440 dark and 390 light"}`,
  );
}
console.log(
  `${runs} runs of the firefox keyboard checks on /docs/env/, ${failed} with a fault`,
);
process.exitCode = failed ? 1 : 0;
