import { fmt, kindName, label, predict, termName, type Factor, type Fit, type Project, type Run, type RunKind } from "./types.ts";
import type { Cell } from "./match.ts";

export interface Figure {
  id: string; title: string; note?: string; is3d?: boolean;
  data: Record<string, unknown>[]; layout: Record<string, any>;
  table: { header: string[]; rows: Cell[][] };
}
export interface View { response: number; i: number; j: number; hold: number[] }

export const INK = "#1d2b33", TEAL = "#0b6e75", ORANGE = "#d9762b", GREY = "#8a979e";
const PALETTE = [TEAL, ORANGE, "#5a5fb0", "#9a3b5b", "#5d7f2a", "#5b6770"];
const SCALE = "Viridis";
const steps = (f: Factor, n: number) => Array.from({ length: n }, (_, i) => f.min + ((f.max - f.min) * i) / (n - 1));
const slug = (s: string) => s.normalize("NFKD").replace(/[^\w]+/g, "-").replace(/^-|-$/g, "").toLowerCase() || "figure";
/** Plotly reads a few HTML tags in text, so names are shown literally. */
const safe = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const lab = (v: { name: string; unit: string }) => safe(label(v));

export const holdText = (p: Project, i: number, j: number, hold: number[]) =>
  p.factors.flatMap((f, k) => (k === i || k === j ? [] : [`${f.name} = ${fmt(hold[k])}${f.unit ? ` ${f.unit}` : ""}`])).join(", ");

const onSlice = (p: Project, r: Run, { i, j, hold }: View) =>
  p.factors.every((f, k) => k === i || k === j || Math.abs(r.x[k] - hold[k]) <= (f.max - f.min) * 1e-3);

function mesh(p: Project, v: View, n: number, value: (x: number[]) => number) {
  const xs = steps(p.factors[v.i], n), ys = steps(p.factors[v.j], n);
  const z = ys.map((b) => xs.map((a) => { const x = [...v.hold]; x[v.i] = a; x[v.j] = b; return value(x); }));
  return { xs, ys, z };
}
const meshTable = (p: Project, v: View, m: ReturnType<typeof mesh>, name: string) => ({
  header: [label(p.factors[v.i]), label(p.factors[v.j]), name],
  rows: m.ys.flatMap((b, r) => m.xs.map((a, c): Cell[] => [a, b, m.z[r][c]])),
});
const slicePoints = (p: Project, v: View) =>
  p.runs.flatMap((r, n) => (r.y[v.response] !== null && onSlice(p, r, v) ? [{ n: n + 1, x: r.x[v.i], y: r.x[v.j], z: r.y[v.response]! }] : []));

export function contour(p: Project, fit: Fit, v: View): Figure {
  const res = p.responses[v.response], m = mesh(p, v, 61, (x) => predict(fit, x)), pts = slicePoints(p, v);
  const held = holdText(p, v.i, v.j, v.hold);
  return {
    id: slug(`${res.name} contour ${p.factors[v.i].name} ${p.factors[v.j].name}`), title: `${res.name}: 2D contour`, note: held,
    data: [
      { type: "contour", x: m.xs, y: m.ys, z: m.z, colorscale: SCALE, ncontours: 12, line: { width: 0.7, color: "rgba(255,255,255,.75)" },
        contours: { showlabels: true, labelfont: { color: "#fff" } }, colorbar: { title: { text: lab(res), side: "right" }, thickness: 12 },
        hovertemplate: `${lab(p.factors[v.i])}: %{x:.4g}<br>${lab(p.factors[v.j])}: %{y:.4g}<br>${lab(res)}: %{z:.4g}<extra></extra>` },
      { type: "scatter", mode: "markers", x: pts.map((q) => q.x), y: pts.map((q) => q.y), text: pts.map((q) => `Case ${q.n}: ${fmt(q.z)}`),
        hovertemplate: "%{text}<extra></extra>", cliponaxis: false, marker: { size: 8, color: ORANGE, line: { color: "#fff", width: 1.3 } }, name: "Simulated cases" },
    ],
    layout: { showlegend: false, xaxis: axis(lab(p.factors[v.i])), yaxis: axis(lab(p.factors[v.j])) },
    table: meshTable(p, v, m, `${label(res)}, predicted`),
  };
}

export function surface(p: Project, fit: Fit, v: View): Figure {
  const res = p.responses[v.response], m = mesh(p, v, 45, (x) => predict(fit, x)), pts = slicePoints(p, v);
  const zs = [...m.z.flat(), ...pts.map((q) => q.z)], lo = Math.min(...zs), hi = Math.max(...zs), gap = (hi - lo) * 0.1 || 1;
  return {
    id: slug(`${res.name} surface ${p.factors[v.i].name} ${p.factors[v.j].name}`), title: `${res.name}: 3D surface`, note: holdText(p, v.i, v.j, v.hold), is3d: true,
    data: [
      { type: "surface", x: m.xs, y: m.ys, z: m.z, colorscale: SCALE, colorbar: { title: { text: lab(res), side: "right" }, thickness: 12, len: 0.75 },
        contours: { z: { show: true, usecolormap: false, color: "rgba(255,255,255,.55)", width: 1 } },
        hovertemplate: `${lab(p.factors[v.i])}: %{x:.4g}<br>${lab(p.factors[v.j])}: %{y:.4g}<br>${lab(res)}: %{z:.4g}<extra></extra>` },
      { type: "scatter3d", mode: "markers", x: pts.map((q) => q.x), y: pts.map((q) => q.y), z: pts.map((q) => q.z), text: pts.map((q) => `Case ${q.n}: ${fmt(q.z)}`),
        hovertemplate: "%{text}<extra></extra>", marker: { size: 4.5, color: ORANGE, line: { color: "#fff", width: 1 } } },
    ],
    layout: {
      showlegend: false,
      scene: {
        xaxis: axis3(label(p.factors[v.i])), yaxis: axis3(label(p.factors[v.j])), zaxis: { ...axis3(""), range: [lo - gap, hi + gap / 2], tickvals: ticks(lo - gap / 3, hi + gap / 2) },
        camera: { eye: { x: -1.45, y: -1.54, z: 0.89 }, center: { x: 0, y: 0, z: -0.12 } }, aspectmode: "manual", aspectratio: { x: 1, y: 1, z: 0.75 },
      },
    },
    table: meshTable(p, v, m, `${label(res)}, predicted`),
  };
}

export function mainEffects(p: Project, fit: Fit, response: number, hold: number[]): Figure {
  const res = p.responses[response];
  const lines = p.factors.map((f, i) => {
    const xs = steps(f, 41);
    return { f, xs, ys: xs.map((a) => { const x = [...hold]; x[i] = a; return predict(fit, x); }) };
  });
  const all = lines.flatMap((l) => l.ys), lo = Math.min(...all), hi = Math.max(...all), pad = (hi - lo) * 0.06 || 1;
  const layout: Record<string, any> = { showlegend: false, grid: { rows: Math.ceil(lines.length / 3), columns: Math.min(3, lines.length), pattern: "independent", xgap: 0.14, ygap: 0.55 } };
  const data = lines.map((l, i) => {
    const s = i ? String(i + 1) : "";
    layout[`xaxis${s}`] = axis(lab(l.f), { nticks: 5 });
    layout[`yaxis${s}`] = axis(i % 3 === 0 ? lab(res) : "", { range: [lo - pad, hi + pad] });
    return { type: "scatter", mode: "lines", x: l.xs, y: l.ys, xaxis: `x${s}`, yaxis: `y${s}`, line: { color: TEAL, width: 2.2 }, hovertemplate: "%{x:.4g}: %{y:.4g}<extra></extra>" };
  });
  return {
    id: slug(`${res.name} main effects`), title: `${res.name}: main effects`, data, layout,
    note: `Each line changes one variable. The others stay at ${p.factors.map((f, i) => `${f.name} = ${fmt(hold[i])}`).join(", ")}.`,
    table: { header: ["Variable", "Value", label(res)], rows: lines.flatMap((l) => l.xs.map((x, k): Cell[] => [label(l.f), x, l.ys[k]])) },
  };
}

export function interaction(p: Project, fit: Fit, v: View): Figure {
  const res = p.responses[v.response], a = p.factors[v.i], b = p.factors[v.j], xs = steps(a, 41);
  const levels = [b.min, (b.min + b.max) / 2, b.max];
  const ys = levels.map((l) => xs.map((q) => { const x = [...v.hold]; x[v.i] = q; x[v.j] = l; return predict(fit, x); }));
  return {
    id: slug(`${res.name} interaction ${a.name} ${b.name}`), title: `${res.name}: interaction`, note: holdText(p, v.i, v.j, v.hold),
    data: levels.map((l, k) => ({ type: "scatter", mode: "lines", x: xs, y: ys[k], name: `${fmt(l)}${b.unit ? ` ${safe(b.unit)}` : ""}`, line: { color: PALETTE[k], width: 2.2, dash: ["solid", "dash", "dot"][k] } })),
    layout: { xaxis: axis(lab(a)), yaxis: axis(lab(res)), showlegend: true, legend: { title: { text: safe(b.name) }, orientation: "h", y: 1.02, yanchor: "bottom", x: 0 } },
    table: { header: [label(a), label(b), label(res)], rows: levels.flatMap((l, k) => xs.map((x, n): Cell[] => [x, l, ys[k][n]])) },
  };
}

export function pareto(p: Project, fit: Fit, response: number): Figure {
  const res = p.responses[response], hasT = fit.t_critical !== null && fit.coefficients.slice(1).every((c) => c.t !== null);
  const bars = fit.coefficients.slice(1).map((c) => ({ name: termName(c.term, p.factors), v: Math.abs(hasT ? c.t! : c.coded), sign: Math.sign(c.coded) })).sort((x, y) => x.v - y.v);
  const what = hasT ? "Standardised effect, |t|" : `Coded effect on ${label(res)}`;
  const bar = (sign: number, name: string, color: string) => {
    const b = bars.filter((q) => (sign > 0 ? q.sign >= 0 : q.sign < 0));
    return { type: "bar", orientation: "h", x: b.map((q) => q.v), y: b.map((q) => safe(q.name)), name, marker: { color }, hovertemplate: "%{y}: %{x:.4g}<extra></extra>" };
  };
  return {
    id: slug(`${res.name} pareto`), title: `${res.name}: Pareto chart of effects`,
    note: hasT ? "Bars past the dashed line pass the 95% test. For simulations, use this as a ranking, not proof." : "Ranked by coded coefficient, because the fit has no error estimate for a 95% test.",
    data: [bar(1, "Raises the result", TEAL), bar(-1, "Lowers the result", ORANGE)],
    layout: {
      barmode: "stack", xaxis: axis(safe(what), { rangemode: "tozero" }), yaxis: { ...axis(""), dtick: 1, categoryorder: "array", categoryarray: bars.map((b) => safe(b.name)), showgrid: false },
      showlegend: true, legend: { orientation: "h", y: 1.02, yanchor: "bottom", x: 0 },
      shapes: hasT ? [{ type: "line", x0: fit.t_critical, x1: fit.t_critical, y0: 0, y1: 1, yref: "paper", line: { color: INK, dash: "dash", width: 1.3 } }] : [],
    },
    table: { header: ["Term", what, "Direction"], rows: bars.toReversed().map((b): Cell[] => [b.name, b.v, b.sign < 0 ? "lowers" : "raises"]) },
  };
}

const pointTraces = (fit: Fit, y: (q: Fit["points"][number]) => number, x: (q: Fit["points"][number]) => number) =>
  [true, false].map((used) => {
    const pts = fit.points.filter((q) => q.fit === used);
    return { type: "scatter", mode: "markers", name: used ? "Used in the fit" : "Check cases", x: pts.map(x), y: pts.map(y), text: pts.map((q) => `Case ${q.run + 1}`),
      hovertemplate: "%{text}<br>%{x:.4g}, %{y:.4g}<extra></extra>", marker: { size: 8, color: used ? TEAL : "#fff", symbol: used ? "circle" : "diamond", line: { color: used ? "#fff" : ORANGE, width: used ? 1 : 2 } } };
  }).filter((t) => t.x.length);
const topLegend = { orientation: "h", y: 1.02, yanchor: "bottom", x: 0 };

export function predictedActual(p: Project, fit: Fit, response: number): Figure {
  const res = p.responses[response], all = fit.points.flatMap((q) => [q.actual, q.predicted]);
  const lo = Math.min(...all), hi = Math.max(...all), pad = (hi - lo) * 0.06 || 1, range = [lo - pad, hi + pad];
  return {
    id: slug(`${res.name} predicted vs simulated`), title: `${res.name}: predicted vs simulated`, note: "Points close to the line mean the equation follows the simulation well.",
    data: [{ type: "scatter", mode: "lines", x: range, y: range, line: { color: GREY, width: 1.3 }, hoverinfo: "skip", showlegend: false }, ...pointTraces(fit, (q) => q.predicted, (q) => q.actual)],
    layout: { xaxis: axis(`Simulated ${lab(res)}`, { range }), yaxis: axis(`Predicted ${lab(res)}`, { range }), showlegend: true, legend: topLegend },
    table: { header: ["Case", "Used in the fit", "Simulated", "Predicted", "Residual"], rows: fit.points.map((q): Cell[] => [q.run + 1, q.fit ? "yes" : "no", q.actual, q.predicted, q.residual]) },
  };
}

export function residuals(p: Project, fit: Fit, response: number): Figure {
  const res = p.responses[response];
  return {
    id: slug(`${res.name} residuals`), title: `${res.name}: residuals`, note: "Look for random scatter around zero. A curve or funnel means the equation misses something.",
    data: pointTraces(fit, (q) => q.residual, (q) => q.predicted),
    layout: { xaxis: axis(`Predicted ${lab(res)}`), yaxis: axis("Residual (simulated − predicted)", { zeroline: true, zerolinecolor: GREY }), showlegend: true, legend: topLegend },
    table: { header: ["Case", "Predicted", "Residual"], rows: fit.points.map((q): Cell[] => [q.run + 1, q.predicted, q.residual]) },
  };
}

/** Inverse of the standard normal distribution (Acklam's approximation). */
export function normalQuantile(p: number): number {
  const a = [-39.69683028665376, 220.9460984245205, -275.9285104469687, 138.357751867269, -30.66479806614716, 2.506628277459239];
  const b = [-54.47609879822406, 161.5858368580409, -155.6989798598866, 66.80131188771972, -13.28068155288572];
  const c = [-0.007784894002430293, -0.3223964580411365, -2.400758277161838, -2.549732539343734, 4.374664141464968, 2.938163982698783];
  const d = [0.007784695709041462, 0.3224671290700398, 2.445134137142996, 3.754408661907416];
  const poly = (k: number[], x: number) => k.reduce((s, v) => s * x + v, 0);
  if (p > 0.5) return -normalQuantile(1 - p);
  if (p < 0.02425) { const q = Math.sqrt(-2 * Math.log(p)); return poly(c, q) / (poly(d, q) * q + 1); }
  const q = p - 0.5, r = q * q;
  return (poly(a, r) * q) / (poly(b, r) * r + 1);
}

export function normalPlot(p: Project, fit: Fit, response: number): Figure | null {
  const pts = fit.points.filter((q) => q.fit && q.studentized !== null).sort((a, b) => a.studentized! - b.studentized!);
  if (pts.length < 4) return null;
  const res = p.responses[response], n = pts.length, z = pts.map((_, i) => normalQuantile((i + 0.625) / (n + 0.25)));
  const ends = [Math.min(z[0], pts[0].studentized!), Math.max(z[n - 1], pts[n - 1].studentized!)];
  return {
    id: slug(`${res.name} normal probability`), title: `${res.name}: normal probability`, note: "Points along the line mean the errors are spread normally.",
    data: [{ type: "scatter", mode: "lines", x: ends, y: ends, line: { color: GREY, width: 1.3 }, hoverinfo: "skip" },
      { type: "scatter", mode: "markers", x: pts.map((q) => q.studentized), y: z, text: pts.map((q) => `Case ${q.run + 1}`), hovertemplate: "%{text}<extra></extra>", marker: { size: 8, color: TEAL, line: { color: "#fff", width: 1 } } }],
    layout: { xaxis: axis("Studentised residual"), yaxis: axis("Expected normal value"), showlegend: false },
    table: { header: ["Case", "Studentised residual", "Expected normal value"], rows: pts.map((q, i): Cell[] => [q.run + 1, q.studentized, z[i]]) },
  };
}

export const mapPoints = (p: Project, i: number, j: number, hold: number[], n = 61) =>
  mesh(p, { response: 0, i, j, hold }, n, () => 0);

export function goalMap(p: Project, i: number, j: number, best: number[], cells: { desirability: number; feasible: boolean }[], n = 61): Figure {
  const v = { response: 0, i, j, hold: best }, m = mapPoints(p, i, j, best, n);
  const at = (r: number, c: number) => cells[r * n + c];
  const z = m.ys.map((_, r) => m.xs.map((_, c) => (at(r, c).feasible ? at(r, c).desirability : null)));
  return {
    id: slug(`goal map ${p.factors[i].name} ${p.factors[j].name}`), title: "How well each design meets your goals",
    note: [holdText(p, i, j, best), "Blank areas break a limit. The star is the proposed design."].filter(Boolean).join(". "),
    data: [
      { type: "heatmap", x: m.xs, y: m.ys, z, zmin: 0, zmax: 1, colorscale: SCALE, hoverongaps: false, colorbar: { title: { text: "Desirability (0 to 1)", side: "right" }, thickness: 12 },
        hovertemplate: `${lab(p.factors[i])}: %{x:.4g}<br>${lab(p.factors[j])}: %{y:.4g}<br>Desirability: %{z:.3f}<extra></extra>` },
      { type: "scatter", mode: "markers", x: [best[i]], y: [best[j]], cliponaxis: false, hovertemplate: "Proposed design<extra></extra>", marker: { symbol: "star", size: 17, color: ORANGE, line: { color: "#fff", width: 1.4 } } },
    ],
    layout: { showlegend: false, xaxis: axis(lab(p.factors[i]), { showgrid: false, range: [m.xs[0], m.xs.at(-1)] }), yaxis: axis(lab(p.factors[j]), { showgrid: false, range: [m.ys[0], m.ys.at(-1)] }) },
    table: { header: [label(p.factors[v.i]), label(p.factors[v.j]), "Desirability", "Within limits"], rows: m.ys.flatMap((b, r) => m.xs.map((a, c): Cell[] => [a, b, at(r, c).desirability, at(r, c).feasible ? "yes" : "no"])) },
  };
}

const marks: [RunKind, string, string][] = [
  ["corner", TEAL, "square"], ["axial", PALETTE[2], "circle"], ["edge", TEAL, "circle"], ["design", TEAL, "circle"], ["center", ORANGE, "circle"], ["check", ORANGE, "diamond-open"],
];

/** Where the cases of a design lie, in coded units: −1 is the minimum of a variable and +1 the maximum. */
export function arrangement(method: string, factors: Factor[], runs: { kind: RunKind; coded: number[] }[], axes: number[]): Figure {
  const flat = axes.length === 2;
  const names = factors.map((f, i) => ({ name: f.name.trim() || `Variable ${i + 1}`, unit: f.unit }));
  const known = (f: Factor) => Number.isFinite(f.min) && Number.isFinite(f.max) && f.min < f.max;
  const real = (i: number, c: number) => { const f = factors[i]; return known(f) ? `${fmt((f.min + f.max) / 2 + (c * (f.max - f.min)) / 2)}${f.unit.trim() && ` ${f.unit}`}` : fmt(c, 3); };
  const reach = Math.max(1, ...runs.flatMap((r) => r.coded.map(Math.abs))) * 1.12;
  const hidden = factors.length > axes.length;
  const traces = marks.flatMap(([kind, color, symbol]) => {
    const spots = new Map<string, { at: number[]; cases: number[] }>();
    runs.forEach((r, n) => {
      if (r.kind !== kind) return;
      const at = axes.map((a) => r.coded[a]), key = at.map((v) => v.toFixed(6)).join();
      const spot = spots.get(key) ?? { at, cases: [] };
      spot.cases.push(n + 1); spots.set(key, spot);
    });
    if (!spots.size) return [];
    const all = [...spots.values()], [x, y, z] = [0, 1, 2].map((d) => all.map((s) => s.at[d])), base = flat ? 11 : 10;
    return [{
      type: flat ? "scatter" : "scatter3d", mode: "markers", name: kindName[kind], x, y, ...(flat ? { cliponaxis: false } : { z }),
      text: all.map((s) => [`${kindName[kind]}: ${s.cases.length === 1 ? "case" : `${s.cases.length} cases,`} ${s.cases.slice(0, 8).join(", ")}${s.cases.length > 8 ? " …" : ""}`,
        ...axes.map((a, d) => `${safe(names[a].name)} = ${safe(real(a, s.at[d]))}`)].join("<br>")),
      hovertemplate: "%{text}<extra></extra>",
      marker: { symbol, color, size: all.map((s) => base * Math.min(2, s.cases.length ** 0.25)), opacity: 1, line: { color: symbol.endsWith("open") ? color : "#fff", width: symbol.endsWith("open") ? 2 : 1 } },
    }];
  });
  const line = { color: GREY, width: flat ? 1.3 : 3 };
  // Lines through the centre show how deep the axial points lie.
  const spokes = flat ? [] : runs.filter((r) => r.kind === "axial" && axes.some((a) => r.coded[a] !== 0)).map((r) => {
    const [x, y, z] = axes.map((a) => [0, r.coded[a]]);
    return { type: "scatter3d", mode: "lines", x, y, z, hoverinfo: "skip", showlegend: false, line: { color: "#b9bbdf", width: 3 } };
  });
  const box = flat
    ? { type: "scatter", x: [-1, 1, 1, -1, -1], y: [-1, -1, 1, 1, -1], line }
    : (() => {
      const ends = [-1, 1].flatMap((a) => [-1, 1].flatMap((b) => [[[-1, a, b], [1, a, b]], [[a, -1, b], [a, 1, b]], [[a, b, -1], [a, b, 1]]]));
      const [x, y, z] = [0, 1, 2].map((d) => ends.flatMap(([p, q]) => [p[d], q[d], null]));
      return { type: "scatter3d", x, y, z, line };
    })();
  const scale = (a: number) => ({ zeroline: false, range: [-reach, reach], tickvals: [-1, 0, 1], ticktext: known(factors[a]) ? [factors[a].min, (factors[a].min + factors[a].max) / 2, factors[a].max].map((v) => fmt(v)) : ["Min", "Centre", "Max"] });
  return {
    id: slug(`${method} arrangement`), title: `${method}: arrangement of the cases`, is3d: !flat,
    note: `The ${flat ? "square" : "box"} shows your limits.${flat ? "" : " Drag to turn it."}${hidden ? ` Only ${axes.length} of the ${factors.length} variables fit in one view, so a bigger point stands for several cases that differ in the others.` : ""}`,
    data: [{ ...box, mode: "lines", hoverinfo: "skip", showlegend: false }, ...spokes, ...traces],
    layout: {
      showlegend: true, legend: { ...topLegend, itemsizing: "constant" },
      ...(flat
        ? { xaxis: axis(lab(names[axes[0]]), { ...scale(axes[0]), constrain: "domain" }), yaxis: axis(lab(names[axes[1]]), { ...scale(axes[1]), scaleanchor: "x", constrain: "domain" }) }
        : { scene: { xaxis: { ...axis3(label(names[axes[0]])), ...scale(axes[0]) }, yaxis: { ...axis3(label(names[axes[1]])), ...scale(axes[1]) }, zaxis: { ...axis3(label(names[axes[2]])), ...scale(axes[2]) },
          camera: { eye: { x: -1.14, y: -1.63, z: 0.76 }, center: { x: 0, y: 0, z: -0.13 } }, aspectmode: "cube" } }),
    },
    table: { header: ["Case", "Type", ...names.map((n) => `${n.name}, coded`)], rows: runs.map((r, n): Cell[] => [n + 1, kindName[r.kind], ...r.coded.map((v) => Number(v.toFixed(6)))]) },
  };
}

function axis(title: string, extra: Record<string, unknown> = {}) {
  return { title: { text: title, standoff: 8 }, automargin: true, ticks: "outside", ticklen: 4, tickcolor: GREY, linecolor: GREY, showline: true, gridcolor: "#e6ebee", zeroline: false, ...extra };
}
/** Round steps inside a range. Leaving out the floor keeps the corner labels of a 3D box apart. */
export function ticks(lo: number, hi: number): number[] {
  const raw = (hi - lo) / 5, power = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 5, 10].find((s) => s * power >= raw)! * power, out: number[] = [];
  for (let n = Math.ceil(lo / step); n * step <= hi; n++) out.push(Number((n * step).toPrecision(12)));
  return out;
}
// 3D text shows HTML codes as typed, so angle brackets get look-alikes instead of escapes.
const axis3 = (title: string) => ({ title: { text: title.replaceAll("<", "‹").replaceAll(">", "›") }, gridcolor: "#cfd8dc", backgroundcolor: "#f6f8f9", showbackground: true, nticks: 6 });

/** Adds the size, fonts and margins that suit the screen or a printed figure. */
export function styled(f: Figure, o: { width?: number; height?: number; font: number; title: boolean }): Record<string, any> {
  const sub = f.note && o.title ? `<br><span style="font-size:${Math.round(o.font * 0.9)}px;color:#5b6770">${wrap(safe(f.note), o.width ? Math.floor(o.width / (o.font * 0.5)) : 90)}</span>` : "";
  const lines = sub.split("<br>").length;
  const legend = f.layout.legend ? o.font * 2.4 : 0;
  const layout: Record<string, any> = {
    ...structuredClone(f.layout), width: o.width, height: o.height, autosize: !o.width,
    paper_bgcolor: "#fff", plot_bgcolor: "#fff", font: { family: "Arial, Helvetica, sans-serif", size: o.font, color: INK },
    margin: { l: o.font * 4.5, r: o.font * 1.5, b: o.font * 3.8, t: (o.title ? o.font * (2.4 + 1.45 * lines) : o.font * 1.2) + legend },
    ...(o.title ? { title: { text: `<b>${safe(f.title)}</b>${sub}`, x: 0.01, xanchor: "left", y: 1, yanchor: "top", yref: "container", pad: { t: o.font * 1.6 }, font: { size: o.font * 1.15 } } } : {}),
  };
  if (f.is3d) {
    layout.margin = { ...layout.margin, l: 0, r: 0, b: 0 };
    for (const a of ["xaxis", "yaxis", "zaxis"]) {
      layout.scene[a].tickfont = { size: o.font * 0.9 };
      layout.scene[a].title.font = { size: o.font };
    }
    if (o.width && o.width < 400) for (const a of ["x", "y", "z"]) layout.scene.camera.eye[a] *= 1.15;
  }
  return layout;
}
function wrap(s: string, width: number) {
  const out = [""];
  for (const w of s.split(" ")) {
    if (out.at(-1)!.length + w.length + 1 > width && out.at(-1)) out.push(w);
    else out[out.length - 1] += (out.at(-1) ? " " : "") + w;
  }
  return out.join("<br>");
}
