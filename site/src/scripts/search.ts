type Hit = { url: string; title: string; excerpt: string };
type Page = {
  url: string;
  meta: { title?: string };
  excerpt: string;
  sub_results: Hit[];
};
type Pagefind = {
  debouncedSearch(
    query: string,
  ): Promise<{ results: { data(): Promise<Page> }[] } | null>;
  destroy(): Promise<void>;
};

const pagesShown = 8;
const sectionsShown = 3;

const failure = import.meta.env.DEV
  ? "Search is available on the built site."
  : "The search index could not be fetched. Press a key to try again.";

function fetchPagefind(attempt: number): Promise<Pagefind> {
  const url = `/pagefind/pagefind.js${attempt ? `?attempt=${attempt}` : ""}`;
  return import(/* @vite-ignore */ url);
}

export async function startSearch(dialog: HTMLDialogElement) {
  const input = dialog.querySelector("input")!;
  const list = dialog.querySelector<HTMLElement>("[data-search-list]")!;
  const status = dialog.querySelector<HTMLElement>("[data-search-status]")!;
  let index: Promise<Pagefind> | undefined;
  let attempts = 0;

  const row = (url: string, title: string, excerpt: string, sub: boolean) => {
    const link = document.createElement("a");
    link.href = url;
    if (sub) link.className = "sub";
    const name = document.createElement("strong");
    name.textContent = title;
    const text = document.createElement("span");
    text.innerHTML = excerpt;
    link.append(name, text);
    return link;
  };

  const show = (pages: Page[], total: number) => {
    const rows = pages.flatMap((page) => {
      const title = page.meta.title ?? page.url;
      const sections = page.sub_results
        .filter((hit) => hit.url !== page.url)
        .slice(0, sectionsShown);
      return [
        row(page.url, title, page.excerpt, false),
        ...sections.map((hit) => row(hit.url, hit.title, hit.excerpt, true)),
      ];
    });
    rows[0]?.toggleAttribute("data-first", true);
    list.replaceChildren(...rows);
    list.scrollTop = 0;
    status.textContent = `${total} ${total === 1 ? "page" : "pages"}`;
  };

  dialog.addEventListener("keydown", (event) => {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") {
      if (event.key === "Enter" && event.target === input) {
        const first = list.querySelector("a");
        if (first) first.click();
        else if (!index) search();
      }
      return;
    }
    const links = [...list.querySelectorAll("a")];
    const at = links.indexOf(document.activeElement as HTMLAnchorElement);
    const next = event.key === "ArrowDown" ? at + 1 : at - 1;
    event.preventDefault();
    (next < 0 ? input : links[Math.min(next, links.length - 1)])?.focus();
  });
  list.addEventListener("click", (event) => {
    if ((event.target as Element).closest("a")) dialog.close();
  });

  const giveUp = (failed: Promise<Pagefind>, query: string) => {
    if (index === failed) {
      index = undefined;
      failed.then((pagefind) => pagefind.destroy()).catch(() => {});
    }
    if (input.value.trim() !== query) return;
    list.replaceChildren();
    status.textContent = failure;
  };
  const search = async () => {
    const query = input.value.trim();
    index ??= fetchPagefind(attempts++);
    const asked = index;
    try {
      const pagefind = await asked;
      if (!query) {
        if (input.value.trim()) return;
        list.replaceChildren();
        status.textContent = "";
        return;
      }
      const found = await pagefind.debouncedSearch(query);
      if (!found) return;
      const pages = await Promise.all(
        found.results.slice(0, pagesShown).map((result) => result.data()),
      );
      if (input.value.trim() === query) show(pages, found.results.length);
    } catch {
      giveUp(asked, query);
    }
  };
  input.addEventListener("input", search);
  await search();
}
