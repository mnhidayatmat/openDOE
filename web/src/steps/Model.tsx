import { useState } from "react";
import { api } from "../api.ts";
import { startTerms } from "../designs.ts";
import { equation, fmt, fmtP, quadraticTerms, termName, type Fit, type Outcome, type Project, type Term } from "../types.ts";
import { Note, Tabs } from "../ui.tsx";

const same = (a: Term, b: Term) => a.every((v, i) => v === b[i]);

export function verdict(fit: Fit): { kind: "good" | "warn" | "error"; text: string } {
  const ys = fit.points.map((q) => q.actual), span = Math.max(...ys) - Math.min(...ys);
  const miss = fit.check_rmse === null || !span ? null : fit.check_rmse / span;
  const q = fit.pred_r2;
  if (q === null && miss === null) return { kind: "warn", text: "There is not enough data to judge this fit. Add more cases." };
  if ((q ?? 1) < 0.7 || (miss ?? 0) > 0.2) return { kind: "error", text: "Weak fit. Don't rely on the optimum yet. Add cases or narrow the limits." };
  if ((q ?? 1) < 0.9 || (miss ?? 0) > 0.1) return { kind: "warn", text: "Fair fit. Good for seeing trends, but confirm any optimum carefully." };
  return { kind: "good", text: miss === null ? "Good fit by its own cases. Add check cases to test it properly." : "Good fit. It also predicts the check cases well." };
}

export function Model({ project: p, outcomes, response, setResponse, change }: {
  project: Project; outcomes: Outcome[]; response: number; setResponse: (i: number) => void; change: (f: (p: Project) => Project) => void;
}) {
  const [error, setError] = useState("");
  const out = outcomes[response], all = quadraticTerms(p.factors.length), kept = p.terms[response] ?? all;
  const start = startTerms(p.design, p.factors.length), changed = JSON.stringify(p.terms[response]) !== JSON.stringify(start);
  const restore = <button onClick={() => setTerms(start)}>{start ? "Use the starting terms" : "Use all terms"}</button>;
  const setTerms = (t: Term[] | null) => change((q) => ({ ...q, terms: q.terms.map((o, i) => (i === response ? t : o)) }));
  const tabs = <Tabs label="Result" items={p.responses.map((r) => r.name)} value={response} onChange={setResponse} />;
  if (!out) return <p>Calculating…</p>;
  const fit = out.ok;
  const toggle = (t: Term) => {
    const on = kept.some((k) => same(k, t));
    setTerms(on ? kept.filter((k) => !same(k, t)) : all.filter((k) => same(k, t) || kept.some((q) => same(q, k))));
  };
  const needed = (t: Term) => t.reduce((a, b) => a + b) === 1 && kept.some((k) => k.reduce((a, b) => a + b) > 1 && k.some((e, i) => e > 0 && t[i] > 0));
  const dropped = all.filter((t) => !kept.some((k) => same(k, t)));
  const simplify = async () => { setError(""); try { setTerms(await api.simplify(p, response)); } catch (e) { setError((e as Error).message); } };
  const v = fit && verdict(fit);
  // With too few finished cases, offer the largest equation they can support: first without the curves, then straight lines only.
  const finished = p.runs.filter((r) => r.fit && Number.isFinite(r.y[response])).length;
  const smaller = kept.length + 1 > finished
    ? [kept.filter((t) => !t.includes(2)), kept.filter((t) => t.filter(Boolean).length === 1 && !t.includes(2))].find((t) => t.length && t.length < kept.length && t.length + 1 <= finished)
    : undefined;

  return (
    <>
      <header className="lead"><h2>Does the equation follow the simulation?</h2><p>{start ? "The equation starts with the terms that your screening method supports. Use a response surface method for a full curved equation." : "A curved (quadratic) equation is fitted to the finished cases."}</p></header>
      {tabs}
      {error && <Note kind="error">{error}</Note>}
      {out.error !== undefined && <Note kind="warn">{out.error}{smaller ? <> {smaller.some((t) => t.filter(Boolean).length > 1) ? "Without the curved terms" : "With straight lines only"}, the equation needs {smaller.length + 1} cases. <button onClick={() => setTerms(smaller)}>Use the simpler equation</button></> : changed && <> {restore}</>}</Note>}
      {fit && v && <>
        <Note kind={v.kind}>{v.text}</Note>
        <dl className="stats">
          <div><dt>R²</dt><dd>{fit.r2?.toFixed(4) ?? "–"}</dd><small>Fit to its own cases</small></div>
          <div><dt>Adjusted R²</dt><dd>{fit.adj_r2?.toFixed(4) ?? "–"}</dd><small>Allows for the number of terms</small></div>
          <div><dt>Predicted R²</dt><dd>{fit.pred_r2?.toFixed(4) ?? "–"}</dd><small>Predicting cases left out in turn</small></div>
          <div><dt>Check error</dt><dd>{fmt(fit.check_rmse)}</dd><small>{fit.check_n ? `Typical miss on ${fit.check_n} check cases${p.responses[response].unit && `, in ${p.responses[response].unit}`}` : "No check cases yet"}</small></div>
        </dl>
        {fit.notes.map((n) => <Note key={n}>{n}</Note>)}
        <section>
          <div className="row"><h3>ANOVA</h3><div><button onClick={simplify}>Remove weak terms</button> {changed && restore}</div></div>
          <div className="scroll"><table className="anova">
            <thead><tr><th>Keep</th><th>Source</th><th className="r">Coded coefficient</th><th className="r">Sum of squares</th><th className="r">df</th><th className="r">Mean square</th><th className="r">F</th><th className="r">p</th></tr></thead>
            <tbody>
              {fit.anova.map((r) => (
                <tr key={r.source} className={r.term ? "" : "total"}>
                  <td>{r.term && <input type="checkbox" aria-label={`Keep ${r.source}`} checked disabled={needed(r.term)} title={needed(r.term) ? "A higher term needs this one" : undefined} onChange={() => toggle(r.term!)} />}</td>
                  <td>{r.source}</td><td className="r">{r.term ? fmt(fit.coefficients.find((c) => same(c.term, r.term!))?.coded) : ""}</td>
                  <td className="r">{fmt(r.ss, 5)}</td><td className="r">{r.df}</td><td className="r">{r.ms === null ? "" : fmt(r.ms, 5)}</td>
                  <td className="r">{r.f === null ? "" : fmt(r.f)}</td><td className={`r ${r.p !== null && r.p < 0.05 ? "strong" : ""}`}>{r.p === null ? "" : fmtP(r.p)}</td>
                </tr>))}
              {dropped.map((t) => <tr key={termName(t, p.factors)} className="off"><td><input type="checkbox" aria-label={`Keep ${termName(t, p.factors)}`} checked={false} onChange={() => toggle(t)} /></td><td>{termName(t, p.factors)}</td><td colSpan={6}>Removed</td></tr>)}
            </tbody>
          </table></div>
          <p className="hint">p below 0.05 (bold) usually means the term matters. Simulations have no random error, so read p as a ranking of importance, not as proof.</p>
        </section>
        <section><h3>Equation in real units</h3><p className="equation">{equation(fit, p.factors, p.responses[response].name)}</p>
          {fit.stationary && <p className="hint">The surface has a {fit.stationary.kind} at {p.factors.map((f, i) => `${f.name} = ${fmt(fit.stationary!.x[i])}`).join(", ")}{fit.stationary.inside ? "." : ", outside your limits, so the best design will sit on an edge."}</p>}
        </section>
      </>}
    </>
  );
}
