import { createElement } from "react";

export const calls = [];
export const place = { pathname: "/" };
const record =
  (name) =>
  (...given) =>
    void calls.push([name, ...given]);
const router = {
  push: record("push"),
  replace: record("replace"),
  prefetch: record("prefetch"),
  refresh: record("refresh"),
  back: record("back"),
  forward: record("forward"),
};

export const useRouter = () => router;
export const usePathname = () => place.pathname;
export const redirect = record("redirect");
export const permanentRedirect = record("permanentRedirect");
export const notFound = record("notFound");
export default function Link(props) {
  calls.push(["link", props]);
  return createElement("a", {});
}
