import test from "node:test";
import assert from "node:assert/strict";
import { clearRuns, ident, mergeRuns, pattern, pickText, remaining, renameIn, textNumbers } from "./link.ts";
import type { CaseStatus, Link, Project } from "./types.ts";

const f = (name: string, from = 0) => ({ name, unit: "", min: 0, max: 1, from });
const output = { file: "a", read: "table" as const, column: 1, rows: 1, find: "", convert: "" };
const link: Link = {
  solver: "openfoam", template: "", marks: [{ file: "U", line: 0, index: 0, old: "1", expr: "Speed*cosd(angle) + 1e5" }],
  run: "Speed {{Speed}} {{latest:Speed_*}}", after: "", remote: false, parallel: 1, minutes: null, outputs: [output, null],
};
const status = (v: Partial<CaseStatus>): CaseStatus => ({ state: "done", started: 0, finished: 0, message: null, warnings: [], y: [], outdated: false, stamp: "", ...v });
const project = (sim?: string) => ({ link, runs: [{ kind: "corner", fit: true, x: [0], y: [1, 2], sim }] }) as unknown as Project;

test("names and renames", () => {
  assert.equal(ident(" Opening width (m) "), "Opening_width_m");
  assert.equal(ident("2nd gap"), "v_2nd_gap");
  const r = renameIn(link, [f("Speed"), f("Angle")], [f("Angle", 0), f("Speed", 1)]);
  assert.equal(r.marks[0].expr, "Angle*cosd(Speed) + 1e5");
  assert.equal(r.run, "Speed {{Angle}} {{latest:Speed_*}}");
});

test("takes each run over once and keeps typed values", () => {
  const s = { dir: "", problem: null, cases: [status({ stamp: "a", y: [5, null] })] };
  const p = mergeRuns(project(), s);
  assert.deepEqual(p.runs[0].y, [5, 2]);
  assert.equal(mergeRuns(p, s), p);
  assert.deepEqual(mergeRuns(p, { ...s, cases: [status({ stamp: "b", y: [null, null] })] }).runs[0].y, [null, 2]);
  assert.equal(mergeRuns(p, { ...s, cases: [status({ stamp: "b", y: [9, null], outdated: true })] }), p);
  assert.deepEqual(clearRuns(p, [0]).runs[0].y, [null, 2]);
  assert.deepEqual(clearRuns(project(), [0]).runs[0].y, [1, 2]);
  assert.deepEqual(remaining(p, { ...s, cases: [status({ state: "failed" })] }), [0]);
  assert.deepEqual(remaining(project(), { ...s, cases: [status({ state: "none" })] }), []);
});

test("result files and numbers in text", () => {
  assert.equal(pattern("postProcessing/p/0/v.dat", "openfoam"), "postProcessing/p/*/v.dat");
  assert.equal(pattern("duct_300.csv", "scflow"), "duct_*.csv");
  const line = "    total    (6.7e-05 -0.001 -1.1e-11) k1";
  assert.deepEqual(textNumbers(line).map((n) => n.text), ["6.7e-05", "-0.001", "-1.1e-11"]);
  assert.deepEqual(pickText(line, 1), { find: "total    (", column: 2 });
  assert.equal(pickText("5 6", 1), undefined);
});
