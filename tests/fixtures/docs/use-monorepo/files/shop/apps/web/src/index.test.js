import assert from "node:assert";
import { test } from "node:test";
import { title } from "./index.js";

test("has a title", () => {
  assert.equal(title, "Shop");
});
