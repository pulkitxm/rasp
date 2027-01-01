// Header of the file

import { a } from "a"; // stays with a
// belongs to b
import { b } from "b";

// starts a new chunk

// belongs to c
import { c } from "c";
import { d } from "d";

export const list = [a, b, c, d];
