import { contour, interaction, mainEffects, normalPlot, pareto, predictedActual, residuals, surface, type View } from "../figures.ts";
import type { Style } from "../exporter.ts";
import { fmt, label, type Outcome, type Project } from "../types.ts";
import { Note, Plot, Tabs } from "../ui.tsx";

export function Plots({ project: p, outcomes, view, setView, style }: { project: Project; outcomes: Outcome[]; view: View; setView: (v: View) => void; style: Style }) {
  const out = outcomes[view.response], fit = out?.ok, { i, j } = view;
  const swap = (a: number, b: number) => setView({ ...view, i: a, j: a === b ? (a === i ? j : i) : b });
  const pick = (value: number, on: (n: number) => void, name: string) => (
    <label>{name} <select value={value} onChange={(e) => on(Number(e.target.value))}>{p.factors.map((f, n) => <option key={n} value={n}>{f.name}</option>)}</select></label>
  );
  const bars = fit && pareto(p, fit, view.response);
  const normal = fit && normalPlot(p, fit, view.response);
  return (
    <>
      <header className="lead"><h2>See how the variables work together</h2><p>Plots show the fitted equation. Orange points are your simulated cases.</p></header>
      <Tabs label="Result" items={p.responses.map((r) => r.name)} value={view.response} onChange={(response) => setView({ ...view, response })} />
      {!fit ? <Note kind="warn">{out?.error ?? "Calculating…"}</Note> : <>
        <div className="controls">
          {pick(i, (n) => swap(n, j), "Across")}{pick(j, (n) => (n === i ? setView({ ...view, i: j, j: i }) : setView({ ...view, j: n })), "Up")}
          {p.factors.map((f, n) => (n === i || n === j ? null : (
            <label key={n}>{label(f)} held at <output>{fmt(view.hold[n])}</output>
              <input type="range" min={f.min} max={f.max} step={(f.max - f.min) / 100} value={view.hold[n]} aria-label={`${f.name} held at`} onChange={(e) => setView({ ...view, hold: view.hold.map((h, m) => (m === n ? Number(e.target.value) : h)) })} />
            </label>)))}
        </div>
        <div className="plots">
          <Plot figure={contour(p, fit, view)} style={style} /><Plot figure={surface(p, fit, view)} style={style} />
          <Plot figure={mainEffects(p, fit, view.response, view.hold)} style={style} height={p.factors.length > 3 ? 560 : 430} /><Plot figure={interaction(p, fit, view)} style={style} />
          <Plot figure={bars!} style={style} height={Math.max(430, bars!.table.rows.length * 17 + 130)} /><Plot figure={predictedActual(p, fit, view.response)} style={style} />
          <Plot figure={residuals(p, fit, view.response)} style={style} />{normal && <Plot figure={normal} style={style} />}
        </div>
      </>}
    </>
  );
}
