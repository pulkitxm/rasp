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
export const formats: Formats | undefined = undefined;
