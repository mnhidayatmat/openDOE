import { useRef, useState } from "react";
import { exportAll, csv, type Format, type Style } from "../exporter.ts";
import { contour, interaction, mainEffects, normalPlot, pareto, predictedActual, residuals, surface, type Figure } from "../figures.ts";
import { equation, label, termName, type Optimum, type Outcome, type Project } from "../types.ts";
import { Note } from "../ui.tsx";
import { caseTable } from "./Cases.tsx";
import { makeGoalMap } from "./Optimize.tsx";

const formats: [Format, string, string][] = [
  ["png", "PNG", "Word and PowerPoint"], ["tiff", "TIFF", "journals that ask for it"], ["svg", "SVG", "sharp 2D figures, editable"],
  ["pdf", "PDF", "LaTeX and print"], ["html", "Interactive HTML", "3D plots people can rotate"], ["csv", "Figure data (CSV)", "redraw in Origin or MATLAB"],
];

function files(p: Project, outcomes: Outcome[], optimum?: Optimum): Record<string, string> {
  const cases = caseTable(p), out: Record<string, string> = { "cases.csv": csv(cases.header, cases.rows) };
  const fits = outcomes.flatMap((o, i) => (o.ok ? [{ fit: o.ok, r: p.responses[i] }] : []));
  out["anova.csv"] = csv(["Result", "Source", "Sum of squares", "df", "Mean square", "F", "p"], fits.flatMap(({ fit, r }) => fit.anova.map((a) => [label(r), a.source, a.ss, a.df, a.ms, a.f, a.p])));
  out["coefficients.csv"] = csv(["Result", "Term", "Coded coefficient", "Standard error", "t", "p"], fits.flatMap(({ fit, r }) => fit.coefficients.map((c) => [label(r), termName(c.term, p.factors), c.coded, c.se, c.t, c.p])));
  out["fit-quality.csv"] = csv(["Result", "Cases in fit", "R2", "Adjusted R2", "Predicted R2", "Standard deviation", "Check cases", "Check RMSE", "Largest check error"], fits.map(({ fit: f, r }) => [label(r), f.n, f.r2, f.adj_r2, f.pred_r2, f.std_dev, f.check_n, f.check_rmse, f.check_max]));
  out["equations.txt"] = [p.sample ? "SAMPLE DATA: made-up formulas, not CFD results.\n" : "", ...fits.map(({ fit, r }) => equation(fit, p.factors, label(r)))].filter(Boolean).join("\n\n") + "\n";
  if (optimum) out["proposed-designs.csv"] = csv([...p.factors.map(label), ...optimum.used.map((u) => `${label(p.responses[u])}, predicted`), "Desirability", "Meets limits"], optimum.solutions.map((s) => [...s.x, ...s.responses.map((r) => r.predicted), s.desirability, s.feasible ? "yes" : "no"]));
  return out;
}

export async function allFigures(p: Project, outcomes: Outcome[], hold: number[], optimum?: Optimum): Promise<Figure[]> {
  const pairs = p.factors.flatMap((_, i) => p.factors.slice(i + 1).map((_, n) => [i, i + 1 + n]));
  const list = outcomes.flatMap((o, response): (Figure | null)[] => (!o.ok ? [] : [
    ...pairs.flatMap(([i, j]) => { const v = { response, i, j, hold }; return [contour(p, o.ok, v), surface(p, o.ok, v), interaction(p, o.ok, v)]; }),
    mainEffects(p, o.ok, response, hold), pareto(p, o.ok, response), predictedActual(p, o.ok, response), residuals(p, o.ok, response), normalPlot(p, o.ok, response),
  ])).filter((f) => f !== null);
  const best = optimum?.solutions[0];
  if (best) for (const [i, j] of pairs) list.push(await makeGoalMap(p, best.x, i, j));
  return list;
}

export function Export({ project: p, outcomes, hold, optimum, style, setStyle }: { project: Project; outcomes: Outcome[]; hold: number[]; optimum?: Optimum; style: Style; setStyle: (s: Style) => void }) {
  const [chosen, setChosen] = useState<Format[]>(["png", "pdf", "html", "csv"]);
  const [progress, setProgress] = useState<[number, number]>();
  const [message, setMessage] = useState<{ kind: "good" | "error"; text: string }>();
  const stop = useRef(false);
  const ready = outcomes.filter((o) => o.ok).length;
  const run = async () => {
    stop.current = false; setMessage(undefined); setProgress([0, 1]);
    try {
      const figures = await allFigures(p, outcomes, hold, optimum);
      const ok = await exportAll({ name: p.name, figures, formats: chosen, style, files: files(p, outcomes, optimum), progress: (a, b) => setProgress([a, b]), cancelled: () => stop.current });
      if (ok) setMessage({ kind: "good", text: `${figures.length} figures exported. The ZIP file is in your downloads.` });
    } catch (e) { setMessage({ kind: "error", text: (e as Error).message }); }
    setProgress(undefined);
  };
  return (
    <>
      <header className="lead"><h2>Take everything with you</h2><p>One ZIP file with every figure, its data, the case table, ANOVA and equations.</p></header>
      <section><h3>Figure size and quality</h3>
        <div className="inline">
          <label>Width <select value={style.mm} onChange={(e) => setStyle({ ...style, mm: Number(e.target.value) })}><option value={90}>90 mm, single column</option><option value={140}>140 mm, one and a half columns</option><option value={190}>190 mm, double column</option></select></label>
          <label>Resolution <select value={style.dpi} onChange={(e) => setStyle({ ...style, dpi: Number(e.target.value) })}><option value={150}>150 dpi, drafts</option><option value={300}>300 dpi, reports</option><option value={500}>500 dpi, journal mixed figures</option><option value={1000}>1000 dpi, journal line art</option></select></label>
          <label><input type="checkbox" checked={style.title} onChange={(e) => setStyle({ ...style, title: e.target.checked })} /> Title and fixed values on the figure</label>
        </div>
        <p className="hint">These settings also apply to the Export menu on each plot. Journals differ, so check the author guide of yours.</p>
        {!style.title && <Note kind="warn">Without titles, state the fixed values of the other variables in your caption.</Note>}
      </section>
      <section><h3>Formats</h3>
        <div className="choices">{formats.map(([f, n, t]) => <label key={f} className={chosen.includes(f) ? "on" : ""}><input type="checkbox" checked={chosen.includes(f)} onChange={(e) => setChosen(e.target.checked ? [...chosen, f] : chosen.filter((c) => c !== f))} /><span><b>{n}</b>{t}</span></label>)}</div>
        <p className="hint">3D surfaces stay pictures inside SVG and PDF files. They are drawn at high resolution to keep them sharp.</p>
      </section>
      {ready < p.responses.length && <Note kind="warn">{ready} of {p.responses.length} results have a fitted equation. Only those get figures.</Note>}
      {!optimum && <Note>Run the search in step 5 to include the goal maps and proposed designs.</Note>}
      {progress ? <div className="inline"><progress max={progress[1]} value={progress[0]} aria-label="Export progress" /><span>{progress[0]} of {progress[1]} files</span><button onClick={() => { stop.current = true; }}>Cancel</button></div>
        : <button className="primary" disabled={!ready || !chosen.length} onClick={run}>Export all as ZIP</button>}
      {message && <Note kind={message.kind}>{message.text}</Note>}
    </>
  );
}
