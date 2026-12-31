import test from "node:test";
import assert from "node:assert/strict";
import { fullSpec, keepResults, startTerms } from "./designs.ts";
import type { DesignSpec } from "./types.ts";

const old: DesignSpec = { kind: "inscribed", half: true, centers: 2, checks: 3 };

test("older studies without a method are CCD", () => {
  assert.deepEqual(fullSpec(old, 3), { method: "ccd", kind: "inscribed", half: false, centers: 2, checks: 3, cases: null });
  assert.deepEqual(fullSpec(old, 3), fullSpec({ ...old, method: "ccd", cases: null }, 3));
});

test("choices of another method don't count as a change", () => {
  const box: DesignSpec = { ...old, method: "boxbehnken" };
  assert.deepEqual(fullSpec(box, 5), fullSpec({ ...box, kind: "faced", half: false, cases: 40 }, 5));
  assert.equal(fullSpec({ ...old, method: "latinhypercube" }, 3).cases, 20);
  assert.equal(fullSpec({ ...old, method: "doptimal" }, 2).cases, 9);
});

test("screening methods start with the terms they support", () => {
  assert.equal(startTerms(old, 3), null);
  assert.deepEqual(startTerms({ ...old, method: "twolevel" }, 2), [[1, 0], [0, 1], [1, 1]]);
  assert.equal(startTerms({ ...old, method: "plackettburman" }, 5)!.length, 5);
  assert.deepEqual(startTerms({ ...old, method: "taguchi" }, 3)!.length, 6);
});

test("a new case table keeps the results of repeated cases in their old place", () => {
  // Two-level factorial with a centre, then a faced CCD: corners, axial points, centre.
  const old = [[0.5, 2], [1.5, 2], [0.5, 10], [1.5, 10], [1, 6]].map((x, i) => ({ kind: "corner" as const, fit: true, x, y: [i + 0.5], sim: `s${i}` }));
  const made = [[0.5, 2], [1.5, 2], [0.5, 10], [1.5, 10], [0.5, 6], [1.5, 6], [1, 2], [1, 10], [1, 6.000000000001]].map((x) => ({ kind: "corner" as const, fit: true, x }));
  const { runs, kept } = keepResults(old, made, [0, 1], [0, -1]);
  assert.equal(kept, 5);
  assert.deepEqual(runs.map((r) => r.x), [[0.5, 2], [1.5, 2], [0.5, 10], [1.5, 10], [1, 6], [0.5, 6], [1.5, 6], [1, 2], [1, 10]]);
  assert.deepEqual(runs.map((r) => r.y), [[0.5, null], [1.5, null], [2.5, null], [3.5, null], [4.5, null], [null, null], [null, null], [null, null], [null, null]]);
  assert.deepEqual(runs.map((r) => r.sim), ["s0", "s1", "s2", "s3", "s4", undefined, undefined, undefined, undefined]);
  // Variables in a new order still match; a new variable matches nothing.
  assert.equal(keepResults(old, made.map((r) => ({ ...r, x: [r.x[1], r.x[0]] })), [1, 0], [0]).kept, 5);
  assert.equal(keepResults(old, made.map((r) => ({ ...r, x: [...r.x, 3] })), [0, 1, -1], [0]).kept, 0);
  // A repeated case that can't keep its number keeps its result but not its simulation.
  const moved = keepResults(old, [made[8], made[4]], [0, 1], [0]);
  assert.deepEqual(moved.runs.map((r) => [r.y[0], r.sim]), [[4.5, undefined], [null, undefined]]);
});
