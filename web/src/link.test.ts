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

test("measures, suggestions and times", async () => {
  const { describeMeasure, newMeasure, suggestions, describeMark, about, caseTime } = await import("./link.ts");
  assert.equal(describeMeasure({ kind: "average", field: "PRES", region: "inlet" }), "average pressure on inlet");
  assert.equal(describeMeasure({ kind: "force", field: "y", region: "@PartSurface_duct" }), "force in y on walls of duct");
  assert.deepEqual(newMeasure("force", ["PRES"], ["inlet"], { kind: "average", field: "VEL", region: "outlet" }).measure, { kind: "force", field: "x", region: "outlet" });
  assert.deepEqual(newMeasure("average", ["PRES"], ["inlet"]).measure, { kind: "average", field: "PRES", region: "inlet" });
  const setting = (label: string, unit: string, line: number) => ({ group: "inlet (velocity)", label, unit, file: "a.sph", line, index: 0, value: "1" });
  const settings = [setting("Speed", "m/s", 3), setting("Turbulence intensity", "%", 4), setting("Turbulence intensity", "%", 9)];
  const factors = [{ name: "Inlet speed", unit: "m/s", min: 0, max: 1 }, { name: "Intensity", unit: "%", min: 0, max: 1 }, { name: "Other", unit: "", min: 0, max: 1 }];
  const found = suggestions(settings, factors, [{ file: "a.sph", line: 4, index: 0, old: "1", expr: "x" }], () => false);
  assert.deepEqual(found.map((s) => s?.line), [3, 9, undefined]);
  assert.deepEqual(suggestions(settings, factors, [], (n) => n === "Inlet_speed").map((s) => s?.line), [undefined, 4, undefined]);
  assert.equal(describeMark({ file: "a.sph", line: 3, index: 0, old: "1", expr: "x" }, settings), "inlet (velocity) › Speed");
  assert.equal(describeMark({ file: "b", line: 0, index: 0, old: "1", expr: "x" }, settings), "b, line 1");
  assert.equal(about(132000, 4, 1), "about 9 min");
  assert.equal(caseTime({ dir: "", problem: null, cases: [status({ started: 1000, finished: 61000 }), status({ state: "running", started: 5 })] }), 60000);
});
