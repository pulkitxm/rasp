import {
  permanentRedirect as nextPermanentRedirect,
  redirect as nextRedirect,
} from "next/navigation";
import { getPathname, type Target } from "./routing";

type Kind = Parameters<typeof nextRedirect>[1];

export function redirect(target: Target, type?: Kind): never {
  nextRedirect(getPathname(target), type);
}

export function permanentRedirect(target: Target, type?: Kind): never {
  nextPermanentRedirect(getPathname(target), type);
}
