// Header of the file

// belongs to b
import { b } from "b";
import { a } from "a"; // stays with a

// starts a new chunk

import { d } from "d";
// belongs to c
import { c } from "c";

export const list = [a, b, c, d];
