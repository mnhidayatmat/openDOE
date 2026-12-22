import { useEffect, useState } from "react";
import { api } from "../api.ts";
import type { Style } from "../exporter.ts";
import { goalMap, mapPoints, type Figure } from "../figures.ts";
import { fmt, label, predict, type Aim, type Goal, type Optimum, type Outcome, type Project } from "../types.ts";
import { NumInput, Note, Plot } from "../ui.tsx";

const aims: [Aim, string][] = [["none", "No goal"], ["maximize", "Maximise"], ["minimize", "Minimise"], ["target", "Hit a target"]];

export async function makeGoalMap(p: Project, best: number[], i: number, j: number): Promise<Figure> {
  const m = mapPoints(p, i, j, best);
  const points = m.ys.flatMap((b) => m.xs.map((a) => best.map((v, n) => (n === i ? a : n === j ? b : v))));
  return goalMap(p, i, j, best, await api.goalMap(p, points));
}

export function Optimize({ project: p, outcomes, optimum, setOptimum, change, style }: {
  project: Project; outcomes: Outcome[]; optimum?: Optimum; setOptimum: (o?: Optimum) => void; change: (f: (p: Project) => Project) => void; style: Style;
}) {
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [map, setMap] = useState<Figure>();
  const [added, setAdded] = useState(false);
  const free = p.factors.map((_, i) => i).filter((i) => p.fixed[i] === null);
  const [pair, setPair] = useState<[number, number]>();
  const shown = pair ?? ([...free, ...p.factors.map((_, i) => i).filter((i) => !free.includes(i))].slice(0, 2) as [number, number]);
  const best = optimum?.solutions[0];
  const setGoal = (i: number, g: Partial<Goal>) => change((q) => ({ ...q, goals: q.goals.map((o, n) => (n === i ? { ...o, ...g } : o)) }));

  useEffect(() => {
    setMap(undefined);
    if (!best) return;
    let live = true;
    makeGoalMap(p, best.x, shown[0], shown[1]).then((f) => live && setMap(f), (e) => live && setError(e.message));
    return () => { live = false; };
  }, [best, shown[0], shown[1]]);

  const run = async () => {
    setBusy(true); setError(""); setAdded(false);
    try { setOptimum(await api.optimize(p)); } catch (e) { setOptimum(undefined); setError((e as Error).message); }
    setBusy(false);
  };
  const confirms = p.runs.map((r, n) => ({ r, n })).filter(({ r }) => r.kind === "confirm");

  return (
    <>
      <header className="lead"><h2>What does the best design look like?</h2><p>Set a goal for at least one result, and any limits it must respect.</p></header>
      <section><h3>Goals and limits</h3>
        <div className="scroll"><table className="form">
          <thead><tr><th>Result</th><th>Goal</th><th>Target</th><th>At least</th><th>At most</th><th>Importance</th></tr></thead>
          <tbody>{p.responses.map((r, i) => { const g = p.goals[i]; return (
            <tr key={i}>
              <td>{label(r)}</td>
              <td><select aria-label={`Goal for ${r.name}`} value={g.aim} onChange={(e) => setGoal(i, { aim: e.target.value as Aim })}>{aims.map(([a, n]) => <option key={a} value={a}>{n}</option>)}</select></td>
              <td>{g.aim === "target" ? <NumInput label={`Target for ${r.name}`} value={g.target} onChange={(target) => setGoal(i, { target })} /> : <span className="calc">–</span>}</td>
              <td><NumInput label={`Lower limit for ${r.name}`} placeholder="no limit" value={g.limit_min} onChange={(limit_min) => setGoal(i, { limit_min })} /></td>
              <td><NumInput label={`Upper limit for ${r.name}`} placeholder="no limit" value={g.limit_max} onChange={(limit_max) => setGoal(i, { limit_max })} /></td>
              <td>{g.aim === "none" ? <span className="calc">–</span> : <select aria-label={`Importance of ${r.name}`} value={g.importance} onChange={(e) => setGoal(i, { importance: Number(e.target.value) })}>{[1, 2, 3, 4, 5].map((n) => <option key={n} value={n}>{n}{n === 1 ? " (normal)" : n === 5 ? " (highest)" : ""}</option>)}</select>}</td>
            </tr>); })}</tbody>
        </table></div>
      </section>
      <section><h3>Variables the search may change</h3>
        <div className="inline">{p.factors.map((f, i) => (
          <span key={i} className="fix"><label><input type="checkbox" checked={p.fixed[i] === null} onChange={(e) => { const v = e.target.checked ? null : (f.min + f.max) / 2; change((q) => ({ ...q, fixed: q.fixed.map((o, n) => (n === i ? v : o)) })); }} /> {label(f)}</label>
            {p.fixed[i] !== null && <label>fixed at <NumInput label={`Fixed value for ${f.name}`} value={p.fixed[i]} onChange={(v) => { if (v !== null) change((q) => ({ ...q, fixed: q.fixed.map((o, n) => (n === i ? v : o)) })); }} /></label>}</span>))}</div>
        <p className="hint">Untick conditions you can't control, such as wind speed, and give the value to design for.</p>
      </section>
      <button className="primary" disabled={busy} onClick={run}>{busy ? "Searching…" : "Find the best design"}</button>
      {error && <Note kind="error">{error}</Note>}
      {best && optimum && <>
        <section>
          <h3>{best.feasible ? "Proposed design" : "Closest design found"}</h3>
          {!best.feasible && <Note kind="error">No design meets all the limits. This one comes closest. Loosen a limit or widen a variable's range.</Note>}
          {best.extrapolated && <Note kind="warn">This design lies further out than the simulated cases, so the prediction is less certain.</Note>}
          <dl className="stats best">{p.factors.map((f, i) => <div key={i}><dt>{f.name}</dt><dd>{fmt(best.x[i])} <small>{f.unit}</small></dd></div>)}</dl>
          <div className="scroll"><table><thead><tr><th>Result</th><th className="r">Predicted</th><th className="r">95% range</th><th className="r">Desirability</th></tr></thead>
            <tbody>{best.responses.map((r, n) => <tr key={n}><td>{label(p.responses[optimum.used[n]])}</td><td className="r">{fmt(r.predicted)}</td><td className="r">{r.interval === null ? "–" : `${fmt(r.predicted - r.interval)} to ${fmt(r.predicted + r.interval)}`}</td><td className="r">{r.desirability === null ? "limit only" : r.desirability.toFixed(3)}</td></tr>)}</tbody></table></div>
          <p className="hint">Overall desirability {best.desirability.toFixed(3)}, where 0 misses a goal and 1 is the best this equation can do. The 95% range assumes random errors, so treat it as a rough guide.</p>
          <button disabled={added} onClick={() => { setAdded(true); change((q) => ({ ...q, runs: [...q.runs, { kind: "confirm", fit: false, x: best.x.map((v) => Number(v.toPrecision(6))), y: q.responses.map(() => null) }] })); }}>{added ? "Added to the case table" : "Add as a confirmation case"}</button>
          <p className="hint">This is a prediction. Simulate it before you use it.</p>
        </section>
        {p.factors.length > 2 && <div className="inline"><label>Map <select aria-label="Variables on the goal map" value={shown.join()} onChange={(e) => setPair(e.target.value.split(",").map(Number) as [number, number])}>
          {p.factors.flatMap((a, i) => p.factors.slice(i + 1).map((b, n) => <option key={`${i},${i + 1 + n}`} value={`${i},${i + 1 + n}`}>{a.name} and {b.name}</option>))}</select></label></div>}
        {map && <Plot figure={map} style={style} height={460} />}
        {optimum.solutions.length > 1 && <section><h3>Other good designs</h3><div className="scroll"><table>
          <thead><tr>{p.factors.map((f, i) => <th key={i} className="r">{label(f)}</th>)}{optimum.used.map((u) => <th key={u} className="r">{label(p.responses[u])}</th>)}<th className="r">Desirability</th></tr></thead>
          <tbody>{optimum.solutions.slice(1).filter((s) => s.feasible).map((s, n) => <tr key={n}>{s.x.map((v, i) => <td key={i} className="r">{fmt(v)}</td>)}{s.responses.map((r, i) => <td key={i} className="r">{fmt(r.predicted)}</td>)}<td className="r">{s.desirability.toFixed(3)}</td></tr>)}</tbody></table></div></section>}
      </>}
      {confirms.length > 0 && <section><h3>Confirmation cases</h3><div className="scroll"><table>
        <thead><tr><th>Case</th><th>Result</th><th className="r">Predicted</th><th className="r">Simulated</th><th className="r">Difference</th></tr></thead>
        <tbody>{confirms.flatMap(({ r, n }) => p.responses.map((res, i) => {
          const fit = outcomes[i]?.ok, guess = fit ? predict(fit, r.x) : null, real = r.y[i];
          return <tr key={`${n}-${i}`}><td>{n + 1}</td><td>{label(res)}</td><td className="r">{fmt(guess)}</td><td className="r">{real === null ? "waiting" : fmt(real)}</td><td className="r">{guess === null || !real ? "–" : `${(((guess - real) / Math.abs(real)) * 100).toFixed(1)}%`}</td></tr>;
        }))}</tbody></table></div><p className="hint">If the difference is too large for your purpose, tick "In fit" for this case in the case table, then search again.</p></section>}
    </>
  );
}
