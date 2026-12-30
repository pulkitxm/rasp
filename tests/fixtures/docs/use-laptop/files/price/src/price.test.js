import assert from "node:assert";
import { test } from "node:test";
import { price } from "./price.js";

test("shows two digits", () => {
  assert.equal(price(405), "4.05");
});
