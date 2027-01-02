export const runs = (output: string): string[] =>
  output
    .trim()
    .split(/\n(?=\$ )/)
    .map((run) => run.trimEnd());
