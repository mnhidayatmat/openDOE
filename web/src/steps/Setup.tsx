import { useEffect, useMemo, useRef, useState } from "react";
import { api } from "../api.ts";
import { available, fullSpec, groups, keepResults, methodOf, methods, range, startTerms } from "../designs.ts";
import type { Style } from "../exporter.ts";
import { arrangement } from "../figures.ts";
import { renameIn } from "../link.ts";
import { NumInput, Note, Plot, UnitInput } from "../ui.tsx";
import { newGoal, quadraticTerms, type CcdKind, type DesignSpec, type Factor, type Method, type Project, type Response, type RunKind } from "../types.ts";

const kinds: [CcdKind, string, string][] = [
  ["faced", "Face-centred", "Stays inside your limits. Best first choice."],
  ["inscribed", "Inscribed", "Stays inside your limits, but the corners move inward."],
  ["circumscribed", "Circumscribed", "Goes beyond your minimum and maximum. Check that those designs are possible."],
];

function Arrangement({ design, factors, style, onCount }: { design: DesignSpec; factors: Factor[]; style: Style; onCount: (n: number | undefined) => void }) {
  const k = factors.length, spec = JSON.stringify(fullSpec(design, k));
  const [made, setMade] = useState<{ name: string; runs: { kind: RunKind; coded: number[] }[] }>();
  const [error, setError] = useState("");
  const [chosen, setChosen] = useState([0, 1, 2]);
  useEffect(() => {
    let live = true;
    // The preview only needs the number of variables, so it works before the names and limits are filled in.
    const plain = factors.map((_, i) => ({ name: `x${i + 1}`, unit: "", min: -1, max: 1 }));
    const t = setTimeout(() => api.design(plain, JSON.parse(spec)).then(
      ({ runs }) => { if (live) { setMade({ name: methodOf(design).name, runs }); setError(""); onCount(runs.filter((r) => r.kind !== "check").length); } },
      (e) => { if (live) { setMade(undefined); setError((e as Error).message); onCount(undefined); } }), 150);
    return () => { live = false; clearTimeout(t); };
  }, [spec, k]);
  const axes = k === 2 ? [0, 1] : chosen.every((a) => a < k) ? chosen : [0, 1, 2];
  const ready = made && made.runs[0].coded.length === k;
  const figure = useMemo(() => (ready ? arrangement(made.name, factors, made.runs, axes) : undefined), [made, factors, axes.join()]);
  // Choosing a variable that another axis shows swaps the two.
  const pick = (d: number, a: number) => setChosen(axes.map((o, n) => (n === d ? a : o === a ? axes[d] : o)));
  return (
    <div className="arrangement">
      {error && <Note kind="error">{error}</Note>}
      {k > 3 && figure && <div className="inline">{["Left to right", "Front to back", "Up"].map((name, d) => (
        <label key={d}>{name} <select value={axes[d]} onChange={(e) => pick(d, Number(e.target.value))}>{factors.map((f, i) => <option key={i} value={i}>{f.name.trim() || `Variable ${i + 1}`}</option>)}</select></label>))}</div>}
      {figure && <Plot key={k === 2 ? "flat" : "box"} figure={figure} style={style} height={460} />}
    </div>
  );
}

export function Setup({ project, change, style, done }: { project: Project; change: (f: (p: Project) => Project) => void; style: Style; done: () => void }) {
  const [factors, setFactors] = useState<(Factor & { from: number })[]>(project.factors.map((f, from) => ({ ...f, from })));
  const [responses, setResponses] = useState<(Response & { from: number })[]>(project.responses.map((r, from) => ({ ...r, from })));
  const [design, setDesign] = useState(project.design);
  const [error, setError] = useState("");
  const [asking, setAsking] = useState<{ kept: number; lost: number } | null>(null);
  const [count, setCount] = useState<number>();
  const k = factors.length, method = methodOf(design), spec = fullSpec(design, k);
  const needed = 1 + (startTerms(design, k) ?? quadraticTerms(k)).length;
  const hasRuns = project.runs.length > 0;
  const results = project.runs.reduce((n, r) => n + (r.y.some((v) => v !== null) ? 1 : 0), 0);
  const sameCases = hasRuns && JSON.stringify([factors.map((f) => [f.min, f.max]), spec]) ===
    JSON.stringify([project.factors.map((f) => [f.min, f.max]), fullSpec(project.design, project.factors.length)]);

  // Without a case table there is nothing to replace, so the entries are saved while typing.
  const first = useRef(true);
  useEffect(() => {
    if (first.current) { first.current = false; return; }
    if (hasRuns) return;
    change((p) => ({
      ...p, factors: factors.map(({ name, unit, min, max }) => ({ name, unit, min, max })), responses: responses.map(({ name, unit }) => ({ name, unit })), design,
      terms: responses.map(() => null), goals: responses.map(() => newGoal()), fixed: factors.map(() => null),
    }));
  }, [factors, responses, design]);

  const patch = (i: number, v: Partial<Factor>) => setFactors(factors.map((f, n) => (n === i ? { ...f, ...v } : f)));
  const save = async (confirmed = false) => {
    setError("");
    const named = factors.map((f) => ({ ...f, name: f.name.trim(), unit: f.unit.trim() }));
    const fs = named.map(({ name, unit, min, max }) => ({ name, unit, min, max }));
    const rs = responses.map((r) => ({ ...r, name: r.name.trim(), unit: r.unit.trim() }));
    if (rs.some((r) => !r.name)) return setError("Every result needs a name, such as Airflow.");
    const all = [...fs, ...rs].map((v) => v.name.toLowerCase());
    if (new Set(all).size !== all.length) return setError("Every variable and result needs its own name.");
    if (fs.some((f) => !Number.isFinite(f.min) || !Number.isFinite(f.max))) return setError("Enter a minimum and maximum for every variable.");
    try {
      const made = (await api.design(fs, spec)).runs.map(({ kind, fit, x }) => ({ kind, fit, x }));
      const carried = keepResults(project.runs, made, factors.map((f) => f.from), rs.map((q) => q.from));
      const lost = results - carried.kept;
      if (!sameCases && lost > 0 && !confirmed) return setAsking({ kept: carried.kept, lost });
      setAsking(null);
      change((p) => ({
        ...p, sample: p.sample && sameCases, factors: fs, responses: rs.map(({ name, unit }) => ({ name, unit })), design: { ...design, half: spec.half },
        runs: sameCases ? p.runs.map((r) => ({ ...r, y: rs.map((q) => (q.from < 0 ? null : r.y[q.from])) }))
          : keepResults(p.runs, made, factors.map((f) => f.from), rs.map((q) => q.from)).runs,
        terms: rs.map((q) => (sameCases && q.from >= 0 ? p.terms[q.from] : startTerms(design, k))),
        goals: rs.map((q) => (p.goals[q.from] ?? newGoal())),
        fixed: sameCases ? p.fixed : fs.map(() => null),
        ...(p.link && { link: { ...renameIn(p.link, p.factors, named), outputs: rs.map((q) => p.link!.outputs[q.from] ?? null) } }),
      }));
      setFactors(fs.map((f, from) => ({ ...f, from })));
      setResponses(rs.map((r, from) => ({ ...r, from })));
      done();
    } catch (e) { setError((e as Error).message); }
  };

  return (
    <>
      <header className="lead"><h2>What can change, and what do you measure?</h2><p>Enter the limits of each variable. The centre is worked out for you.</p></header>
      <section>
        <h3>Variables</h3>
        <div className="scroll"><table className="form">
          <thead><tr><th>Name</th><th>Unit</th><th>Minimum</th><th>Centre</th><th>Maximum</th><th /></tr></thead>
          <tbody>{factors.map((f, i) => (
            <tr key={i}>
              <td><input aria-label={`Variable ${i + 1} name`} value={f.name} placeholder={["Opening width", "Louvre angle"][i] ?? "Name"} onChange={(e) => patch(i, { name: e.target.value })} /></td>
              <td><UnitInput label={`Variable ${i + 1} unit`} value={f.unit} placeholder={["m", "°"][i]} onChange={(unit) => patch(i, { unit })} /></td>
              <td><NumInput label={`Variable ${i + 1} minimum`} value={f.min} onChange={(v) => patch(i, { min: v ?? NaN })} /></td>
              <td className="calc">{Number.isFinite(f.min) && Number.isFinite(f.max) ? Number(((f.min + f.max) / 2).toPrecision(8)) : "–"}</td>
              <td><NumInput label={`Variable ${i + 1} maximum`} value={f.max} onChange={(v) => patch(i, { max: v ?? NaN })} /></td>
              <td><button className="quiet" disabled={k <= 2} aria-label={`Remove variable ${i + 1}`} onClick={() => setFactors(factors.filter((_, n) => n !== i))}>Remove</button></td>
            </tr>))}</tbody>
        </table></div>
        <button disabled={k >= 6} onClick={() => setFactors([...factors, { name: "", unit: "", min: NaN, max: NaN, from: -1 }])}>Add variable</button>
        {k >= 5 && <Note kind="warn">With {k} variables the case count grows quickly. Consider dropping weak variables first.</Note>}
      </section>
      <section>
        <h3>What will you measure?</h3>
        <p className="hint">Just the name and unit. The values come after the cases are run.</p>
        <div className="scroll"><table className="form">
          <thead><tr><th>Name</th><th>Unit</th><th /></tr></thead>
          <tbody>{responses.map((r, i) => (
            <tr key={i}>
              <td><input aria-label={`Result ${i + 1} name`} value={r.name} placeholder="Airflow" onChange={(e) => setResponses(responses.map((q, n) => (n === i ? { ...q, name: e.target.value } : q)))} /></td>
              <td><input className="unit" aria-label={`Result ${i + 1} unit`} value={r.unit} placeholder="m³/s" onChange={(e) => setResponses(responses.map((q, n) => (n === i ? { ...q, unit: e.target.value } : q)))} /></td>
              <td><button className="quiet" disabled={responses.length < 2} aria-label={`Remove result ${i + 1}`} onClick={() => setResponses(responses.filter((_, n) => n !== i))}>Remove</button></td>
            </tr>))}</tbody>
        </table></div>
        <button disabled={responses.length >= 8} onClick={() => setResponses([...responses, { name: "", unit: "", from: -1 }])}>Add result</button>
      </section>
      <section>
        <h3>How should the cases be arranged?</h3>
        <label>Method <select className="method" value={method.id} onChange={(e) => setDesign({ ...design, method: e.target.value as Method, cases: null })}>
          {groups.map((g) => <optgroup key={g} label={g}>{methods.filter((m) => m.group === g).map((m) => (
            <option key={m.id} value={m.id} disabled={!available(m, k)}>{m.name}{available(m, k) ? "" : ` – for ${range(m)} variables`}</option>))}</optgroup>)}
        </select></label>
        <p className="hint">{method.text}</p>
        {method.model !== "quadratic" && <Note kind="warn">This method can't support the full curved equation, so use it to find the variables that matter. Then use a response surface method to optimise.</Note>}
        {method.id === "ccd" && <div className="choices">{kinds.map(([id, name, text]) => (
          <label key={id} className={design.kind === id ? "on" : ""}>
            <input type="radio" name="kind" checked={design.kind === id} onChange={() => setDesign({ ...design, kind: id })} />
            <span><b>{name}</b>{text}</span>
          </label>))}</div>}
        <div className="inline">
          {method.cases && <label>Cases for the fit <NumInput label="Cases for the fit" value={design.cases ?? null} placeholder={String(method.cases(k)[0])} onChange={(v) => setDesign({ ...design, cases: v })} /></label>}
          {method.centers && <label>Centre cases <NumInput label="Centre cases" value={design.centers} onChange={(v) => setDesign({ ...design, centers: v ?? 1 })} /></label>}
          <label>Check cases <NumInput label="Check cases" value={design.checks} onChange={(v) => setDesign({ ...design, checks: v ?? 0 })} /></label>
          {method.half && k >= 5 && <label><input type="checkbox" checked={spec.half} onChange={(e) => setDesign({ ...design, half: e.target.checked })} /> Half design (fewer corner cases)</label>}
        </div>
        <p className="hint">{method.centers && "A simulation normally gives the same answer every time, so one centre case is enough. "}Check cases are left out of the fit and test how well it predicts.</p>
        {count !== undefined && <p className="count"><b>{count + design.checks}</b> simulations: {count} for the fit{design.checks ? ` and ${design.checks} to check it` : ""}.</p>}
        {count !== undefined && count <= needed && <Note kind="warn">The {method.model === "quadratic" ? "full model" : "model"} has {needed} terms, so there would be no spare cases to judge the fit.</Note>}
        <Arrangement design={design} factors={factors} style={style} onCount={setCount} />
      </section>
      {error && <Note kind="error">{error}</Note>}
      {asking ? (
        <Note kind="warn"><p>The new case table replaces the current one. {asking.kept > 0 && <>It keeps the results of {asking.kept} {asking.kept === 1 ? "case" : "cases"} that it repeats, and </>}{asking.kept > 0 ? "clears" : "It clears"} the results of {asking.lost} {asking.lost === 1 ? "case" : "cases"}.</p>
          <button className="danger" onClick={() => save(true)}>Replace cases and clear {asking.lost === 1 ? "1 result" : `${asking.lost} results`}</button> <button onClick={() => setAsking(null)}>Keep current cases</button></Note>
      ) : <button className="primary" onClick={() => save()}>{sameCases ? "Save and continue" : "Create case table"}</button>}
    </>
  );
}
