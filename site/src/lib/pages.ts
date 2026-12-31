const pages = Object.keys(
  import.meta.glob(["../pages/docs/*.astro", "../pages/docs/*/index.astro"]),
).map(
  (file) =>
    `${file.replace("../pages", "").replace(/(\/index)?\.astro$/, "")}/`,
);

export const hasPage = (href: string) => pages.includes(href);
