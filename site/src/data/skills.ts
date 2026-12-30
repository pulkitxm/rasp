const files = import.meta.glob("../../../plugin/skills/*/SKILL.md", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

export type Skill = { name: string; does: string; when: string };

const line = (text: string, key: string) =>
  text.match(new RegExp(`^${key}: (.+?)\\r?$`, "m"))?.[1] ?? "";

export const skills: Skill[] = Object.values(files)
  .map((text) => {
    const description = line(text, "description");
    const split = description.indexOf(" Use ");
    if (split === -1) throw new Error(`no "Use" in: ${description}`);
    return {
      name: line(text, "name"),
      does: description.slice(0, split),
      when: description.slice(split + 1),
    };
  })
  .sort((a, b) => (a.name < b.name ? -1 : 1));
