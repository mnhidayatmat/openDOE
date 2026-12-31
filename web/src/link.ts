import type { Factor, Link, Mark, Measure, MeasureKind, Output, Project, RunStatus, Setting } from "./types.ts";

/** The name a variable has inside formulas. Same rule as `ident` in crates/core/src/expr.rs. */
export const ident = (name: string) => {
  const s = name.trim().replace(/[^\p{L}\p{N}]+/gu, "_").replace(/^_+|_+$/g, "");
  return /^[0-9]/.test(s) ? `v_${s}` : s;
};

const word = /(?<![\p{L}\p{N}_.])[\p{L}_][\p{L}\p{N}_]*/gu;
export const namesIn = (formula: string) => (formula.match(word) ?? []).map((w) => w.toLowerCase());

/** Keeps formulas working after variables get other names. */
export function renameIn(link: Link, from: Factor[], to: (Factor & { from: number })[]): Link {
  const map = new Map(to.flatMap((f) => (f.from < 0 ? [] : [[ident(from[f.from].name).toLowerCase(), ident(f.name)] as const])));
  const formula = (s: string) => s.replace(word, (w) => map.get(w.toLowerCase()) ?? w);
  const command = (s: string) => s.replace(/\{\{(?!\s*latest:)(.*?)\}\}/g, (_, f) => `{{${formula(f)}}}`);
  return { ...link, marks: link.marks.map((m) => ({ ...m, expr: formula(m.expr) })), run: command(link.run), after: command(link.after) };
}

/** Takes over new results. A cell that the user changed later stays as it is, because each run is taken over once. */
export function mergeRuns(p: Project, s: RunStatus): Project {
  let changed = false;
  const runs = p.runs.map((r, i) => {
    const c = s.cases[i];
    if (!c?.stamp || c.outdated || r.sim === c.stamp) return r;
    changed = true;
    return { ...r, sim: c.stamp, y: r.y.map((old, n) => c.y[n] ?? (r.sim && p.link?.outputs[n] ? null : old)) };
  });
  return changed ? { ...p, runs } : p;
}

/** Old results of cases that are simulated again must not stay in the table. */
export const clearRuns = (p: Project, cases: number[]): Project => ({
  ...p, runs: p.runs.map((r, i) => (cases.includes(i) && r.sim ? { ...r, sim: undefined, y: r.y.map((v, n) => (p.link?.outputs[n] ? null : v)) } : r)),
});

export const active = (state: string) => state === "queued" || state === "running" || state === "reading";
/** Cases without an up-to-date result. */
export const remaining = (p: Project, s: RunStatus) =>
  p.runs.flatMap((r, i) => {
    const c = s.cases[i];
    if (!c || active(c.state) || (c.state === "done" && !c.outdated)) return [];
    if (c.state === "prepared" && !c.outdated && p.link?.remote) return [];
    return r.sim || r.y.some((v) => v === null) ? [i] : [];
  });

export const sameSpot = (a: Mark, b: { file: string; line: number; index: number }) => a.file === b.file && a.line === b.line && a.index === b.index;

/** Time folders and cycle numbers differ between cases, so they become `*`. */
export const pattern = (file: string, solver: Link["solver"]) =>
  solver === "openfoam" ? file.split("/").map((s, i, all) => (i > 0 && i < all.length - 1 && /^\d+(\.\d+)?(e-?\d+)?$/.test(s) ? "*" : s)).join("/")
    : solver === "scflow" ? file.replace(/_\d+(\.\w+)$/, "_*$1") : file;

export const textNumbers = (line: string) => [...line.matchAll(/(?<![\w.$])[-+]?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?(?![\w.])/gi)].map((m) => ({ at: m.index, text: m[0] }));
/** How to find a clicked number again: the text before the first number of its line, and its place after that. */
export function pickText(line: string, n: number): Pick<Output, "find" | "column"> | undefined {
  const find = line.slice(0, textNumbers(line)[0]?.at ?? 0).trim();
  return find ? { find, column: n + 1 } : undefined;
}
export const chosen = (o: Output | null | undefined) => Boolean(o && (o.measure || o.read === "table" || o.find.trim()));

export const measureName: Record<MeasureKind, string> = { average: "Average", flow_average: "Flow-weighted average", flow_rate: "Flow rate", force: "Force" };
const fieldNames: Record<string, string> = { PRES: "pressure", TPRS: "total pressure", VEL: "speed", TEMP: "temperature", TURK: "turbulent kinetic energy" };
export const fieldName = (f: string) => fieldNames[f] ?? f;
export const regionName = (r: string) => r.replace(/^@PartSurface_/, "walls of ").replace(/^@/, "");
/** A measured result in words, such as "average pressure on inlet". */
export const describeMeasure = (m: Measure) =>
  m.kind === "flow_rate" ? `flow rate through ${regionName(m.region)}`
    : m.kind === "force" ? `force in ${m.field} on ${regionName(m.region)}`
      : `${m.kind === "average" ? "average" : "flow-weighted average"} ${fieldName(m.field)} on ${regionName(m.region)}`;
export const newMeasure = (kind: MeasureKind, fields: string[], regions: string[], old?: Measure | null): Output => ({
  measure: {
    kind,
    field: kind === "force" ? (["x", "y", "z"].includes(old?.field ?? "") ? old!.field : "x") : kind === "flow_rate" ? "" : old && old.kind !== "force" && old.field ? old.field : fields[0] ?? "PRES",
    region: old?.region ?? regions[0] ?? "",
  },
  file: "", read: "text", column: 1, rows: 1, find: "", convert: "",
});

const sameUnit = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();
/** For each variable that changes nothing yet, the first setting with the same unit that no variable changes. */
export function suggestions(settings: Setting[], factors: Factor[], marks: Mark[], linked: (name: string) => boolean): (Setting | undefined)[] {
  const taken = new Set<Setting>();
  return factors.map((f) => {
    if (!f.unit.trim() || linked(ident(f.name))) return undefined;
    const s = settings.find((s) => !taken.has(s) && sameUnit(s.unit, f.unit) && !marks.some((m) => sameSpot(m, s)));
    if (s) taken.add(s);
    return s;
  });
}
/** What a link changes, in words when the case file is understood. */
export const describeMark = (m: Mark, settings: Setting[]) => {
  const s = settings.find((s) => sameSpot(m, s));
  return s ? `${s.group} › ${s.label}` : `${m.file}, line ${m.line + 1}`;
};

/** Average time of the finished cases, in milliseconds. */
export function caseTime(s: RunStatus): number | undefined {
  const times = s.cases.filter((c) => c.state === "done" && c.started && c.finished > c.started).map((c) => c.finished - c.started);
  return times.length ? times.reduce((a, b) => a + b, 0) / times.length : undefined;
}
/** Rough time for some cases, a few at a time. */
export const about = (each: number, cases: number, parallel: number) => {
  const min = Math.max(1, Math.round((each * Math.ceil(cases / Math.max(1, parallel))) / 60000));
  return min < 90 ? `about ${min} min` : `about ${Math.round(min / 60)} h`;
};
export const newOutput = (file: string): Output => ({ file, read: /\.(dat|csv|xy)$/i.test(file) ? "table" : "text", column: 1, rows: 1, find: "", convert: "" });

export function duration(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  return s < 60 ? `${s} s` : s < 3600 ? `${Math.floor(s / 60)} min ${s % 60} s` : `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`;
}
