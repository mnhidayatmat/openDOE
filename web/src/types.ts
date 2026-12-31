export type Term = number[];
export interface Factor { name: string; unit: string; min: number; max: number }
export interface Response { name: string; unit: string }
export type CcdKind = "faced" | "circumscribed" | "inscribed";
export type Method = "ccd" | "boxbehnken" | "doehlert" | "threelevel" | "doptimal" | "latinhypercube" | "twolevel" | "plackettburman" | "taguchi";
/** Studies that were saved before other methods were added have no method, which means CCD. */
export interface DesignSpec { method?: Method; kind: CcdKind; half: boolean; centers: number; checks: number; cases?: number | null }
export type RunKind = "corner" | "axial" | "edge" | "design" | "center" | "check" | "added" | "confirm";
export interface Run { kind: RunKind; fit: boolean; x: number[]; y: (number | null)[]; /** Simulation that the results came from. */ sim?: string }
export type Aim = "maximize" | "minimize" | "target" | "none";
export interface Goal {
  aim: Aim; target: number | null; low: number | null; high: number | null;
  weight: number; importance: number; limit_min: number | null; limit_max: number | null;
}
export interface Project {
  version: 1; name: string; sample: boolean;
  factors: Factor[]; responses: Response[]; design: DesignSpec; runs: Run[];
  terms: (Term[] | null)[]; goals: Goal[]; fixed: (number | null)[];
  link?: Link;
}

export type Solver = "openfoam" | "openflow" | "scflow";
export interface Mark { file: string; line: number; index: number; old: string; expr: string }
export type MeasureKind = "average" | "flow_average" | "flow_rate" | "force";
/** A result that openDOE measures itself; for a force the field is x, y or z. */
export interface Measure { kind: MeasureKind; field: string; region: string }
export interface Output { measure?: Measure | null; file: string; read: "table" | "text"; column: number; rows: number; find: string; convert: string }
export interface Link {
  solver: Solver; template: string; marks: Mark[]; run: string; after: string;
  remote: boolean; parallel: number; minutes: number | null; outputs: (Output | null)[];
}
export interface CaseStatus {
  state: "none" | "queued" | "running" | "reading" | "prepared" | "done" | "failed" | "stopped";
  started: number; finished: number; message: string | null; warnings: string[]; y: (number | null)[]; outdated: boolean; stamp: string;
}
export interface RunStatus { dir: string; cases: CaseStatus[]; problem: string | null }
/** A number of the case file in plain words. */
export interface Setting { group: string; label: string; unit: string; file: string; line: number; index: number; value: string }
export interface Inspection {
  problem: string | null; files: string[]; formulas: [string, string[]][]; run: string; after: string;
  checks: { ok: boolean; text: string }[]; settings: Setting[]; regions: string[]; fields: string[];
}
export interface Preview {
  file: string; header: string | null; columns: [number | null, string, string | null][]; rows: number; tail: string; value: number | null; problem: string | null;
}
export type Places = Record<Solver, string | null> & { runs: string; set: Record<string, string | null> }

export interface Coefficient { term: Term; coded: number; se: number | null; t: number | null; p: number | null }
export interface AnovaRow { source: string; term: Term | null; ss: number; df: number; ms: number | null; f: number | null; p: number | null }
export interface CasePoint { run: number; fit: boolean; actual: number; predicted: number; residual: number; studentized: number | null }
export interface Fit {
  n: number; coefficients: Coefficient[]; actual: [Term, number][]; anova: AnovaRow[];
  r2: number | null; adj_r2: number | null; pred_r2: number | null; press: number | null; std_dev: number | null;
  check_rmse: number | null; check_max: number | null; check_n: number; t_critical: number | null;
  points: CasePoint[]; stationary: { x: number[]; y: number; kind: string; inside: boolean } | null; notes: string[];
}
export type Outcome = { ok: Fit; error?: undefined } | { error: string; ok?: undefined };
export interface Solution {
  x: number[]; desirability: number; feasible: boolean; extrapolated: boolean;
  responses: { predicted: number; interval: number | null; desirability: number | null }[];
}
export interface Optimum { used: number[]; solutions: Solution[]; ranges: [number, number][] }

export const newGoal = (): Goal => ({ aim: "none", target: null, low: null, high: null, weight: 1, importance: 1, limit_min: null, limit_max: null });
export const label = (v: { name: string; unit: string }) => (v.unit.trim() ? `${v.name} (${v.unit})` : v.name);
export const kindName: Record<RunKind, string> = {
  corner: "Corner", axial: "Axial", edge: "Edge", design: "Design point", center: "Centre", check: "Check", added: "Added", confirm: "Confirmation",
};

/** Short, readable number; never hides the size of small or large values. */
export function fmt(v: number | null | undefined, digits = 4): string {
  if (v == null || !Number.isFinite(v)) return "–";
  if (v === 0) return "0";
  const a = Math.abs(v);
  if (a >= 1e6 || a < 1e-4) return v.toExponential(digits - 1);
  return String(Number(v.toPrecision(digits)));
}
export const fmtP = (p: number | null) => (p == null ? "–" : p < 0.0001 ? "< 0.0001" : p.toFixed(4));
export const quadraticTerms = (k: number): Term[] => {
  const unit = (i: number): Term => Array.from({ length: k }, (_, j) => (i === j ? 1 : 0));
  const out: Term[] = [];
  for (let i = 0; i < k; i++) out.push(unit(i));
  for (let i = 0; i < k; i++) for (let j = i + 1; j < k; j++) { const t = unit(i); t[j] = 1; out.push(t); }
  for (let i = 0; i < k; i++) { const t = unit(i); t[i] = 2; out.push(t); }
  return out;
};
export const termName = (t: Term, f: Factor[]) =>
  t.flatMap((e, i) => (e === 0 ? [] : e === 2 ? [`${f[i].name}²`] : [f[i].name])).join(" × ") || "Constant";
export const predict = (fit: Fit, x: number[]) =>
  fit.actual.reduce((s, [t, c]) => s + c * t.reduce((p, e, i) => p * x[i] ** e, 1), 0);
export const equation = (fit: Fit, f: Factor[], name: string) =>
  `${name} = ` + fit.actual.map(([t, c], i) => {
    const size = fmt(Math.abs(c), 6), body = t.some(Boolean) ? `${size} × ${termName(t, f)}` : size;
    return i === 0 ? (c < 0 ? "−" : "") + body : (c < 0 ? " − " : " + ") + body;
  }).join("");
