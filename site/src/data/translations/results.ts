export type Project = {
  project: string;
  commit: string;
  pages: number;
  languages: number;
  equal: number;
  why: string;
  scripts: { before: number; after: number };
};

export type Formats = {
  languages: number;
  compared: number;
  equal: number;
  why: string;
};

export const app = { pages: 26, languages: 2, texts: 191, links: 4 };
export const projects: Project[] = [];
export const formats: Formats | undefined = {
  languages: 86,
  compared: 1_781_724,
  equal: 1_746_550,
  why: "35,171 of the others call a text that needs values without any: next-intl then shows the source of the text or its key, the written code shows the name of each missing value in braces. The last 3 use a number pattern that next-intl refuses on one call and accepts on the next. Not compared: date patterns with `j` beside another letter for hours or inside a run of letters. Those can differ.",
};
