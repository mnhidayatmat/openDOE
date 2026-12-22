import test from "node:test";
import assert from "node:assert/strict";
import { matchResults } from "./match.ts";
import type { Run } from "./types.ts";

const factors = [{ name: "Width", unit: "m", min: 0, max: 2 }];
const responses = [{ name: "Flow", unit: "m³/s" }, { name: "Speed", unit: "" }];
const runs: Run[] = [0, 1, 2].map((x) => ({ kind: "corner", fit: true, x: [x], y: [null, null] }));

test("matches by case number, not by row order", () => {
  const r = matchResults([["note"], ["Case", "Type", "Width (m)", "flow (M³/s)", "Speed"], [3, "a", 2, 30, 3], [1, "a", 0, 10, null]], factors, responses, runs);
  assert.deepEqual(r.runs.map((x) => x.y), [[10, null], [null, null], [30, 3]]);
  assert.equal(r.filled, 3);
  assert.deepEqual(r.problems, []);
  assert.equal(runs[0].y[0], null);
});

test("refuses rows whose variable values were changed", () => {
  const r = matchResults([["Case", "Width", "Flow"], [1, 0.5, 10], [2, 1, "abc"], [9, 1, 1], [3, 2, 5], [3, 2, 6]], factors, responses, runs);
  assert.deepEqual(r.runs.map((x) => x.y[0]), [null, null, 5]);
  assert.equal(r.problems.length, 5);
});

test("explains missing columns", () => {
  assert.throws(() => matchResults([["a", "b"]], factors, responses, runs), /Case/);
  assert.throws(() => matchResults([["Case", "b"]], factors, responses, runs), /Flow/);
});
