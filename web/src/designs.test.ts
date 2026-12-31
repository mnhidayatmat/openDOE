import test from "node:test";
import assert from "node:assert/strict";
import { fullSpec, startTerms } from "./designs.ts";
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
