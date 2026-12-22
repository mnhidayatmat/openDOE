import test from "node:test";
import assert from "node:assert/strict";
import { ticks } from "./figures.ts";

test("axis steps are round and stay inside the range", () => {
  assert.deepEqual(ticks(0.6, 3.1), [1, 1.5, 2, 2.5, 3]);
  assert.deepEqual(ticks(-0.02, 0.03), [-0.02, -0.01, 0, 0.01, 0.02, 0.03]);
  assert.ok(ticks(1e6, 1.0001e6).length >= 3);
});
