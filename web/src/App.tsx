import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "./api.ts";
import type { Style } from "./exporter.ts";
import type { View } from "./figures.ts";
import { Cases } from "./steps/Cases.tsx";
import { Export } from "./steps/Export.tsx";
import { Model } from "./steps/Model.tsx";
import { Simulate } from "./steps/Simulate.tsx";
import { Optimize } from "./steps/Optimize.tsx";
import { Plots } from "./steps/Plots.tsx";
import { Setup } from "./steps/Setup.tsx";
import { active, clearRuns, mergeRuns } from "./link.ts";
import { blankProject, sampleProject } from "./study.ts";
import type { Optimum, Outcome, Project, RunStatus } from "./types.ts";
import { Note } from "./ui.tsx";

const steps = ["Variables", "Cases", "Simulate", "Model", "Plots", "Optimise", "Export"];
const currentId = () => location.hash.replace(/^#\/?/, "");

export function App() {
  const [id, setId] = useState(currentId);
  useEffect(() => { const f = () => setId(currentId()); addEventListener("hashchange", f); return () => removeEventListener("hashchange", f); }, []);
  return id ? <Study key={id} id={id} /> : <Home />;
}

function Home() {
  const [list, setList] = useState<Awaited<ReturnType<typeof api.list>>>();
  const [error, setError] = useState("");
  const [removing, setRemoving] = useState("");
  const refresh = () => api.list().then(setList, (e) => setError(e.message));
  useEffect(() => { refresh(); }, []);
  const open = async (make: () => Project | Promise<Project>) => {
    try { location.hash = `/${(await api.create(await make())).id}`; } catch (e) { setError((e as Error).message); }
  };
  const example = async (name: string) => {
    try { location.hash = `/${(await api.example(name)).id}`; } catch (e) { setError((e as Error).message); }
  };
  return (
    <main className="home">
      <h1>openDOE</h1>
      <p>Plan simulation cases, find how your variables shape the results, and get a design to test next.</p>
      <div className="bar"><button className="primary" onClick={() => open(blankProject)}>New study</button><button onClick={() => open(sampleProject)}>Open the sample study</button></div>
      <p className="hint">To see openDOE run real simulations, open the <button className="link" onClick={() => example("openfoam")}>OpenFOAM example</button> or the <button className="link" onClick={() => example("openflow")}>openFLOW example</button>.</p>
      {error && <Note kind="error">{error}</Note>}
      {list && list.length > 0 && <section><h2>Your studies</h2><ul className="studies">{list.map((s) => (
        <li key={s.id}><a href={`#/${s.id}`}>{s.name}</a><time>{new Date(s.updated * 1000).toLocaleString()}</time>
          {removing === s.id ? <span><button className="danger" onClick={() => api.remove(s.id).then(refresh, (e) => setError(e.message))}>Delete for good</button> <button onClick={() => setRemoving("")}>Keep</button></span>
            : <button className="quiet" aria-label={`Delete ${s.name}`} onClick={() => setRemoving(s.id)}>Delete</button>}</li>))}</ul></section>}
    </main>
  );
}

function Study({ id }: { id: string }) {
  const [project, setProject] = useState<Project>();
  const [error, setError] = useState("");
  const [saved, setSaved] = useState<"saved" | "saving" | "failed">("saved");
  const [step, setStep] = useState(0);
  const [outcomes, setOutcomes] = useState<Outcome[]>([]);
  const [optimum, setOptimum] = useState<Optimum>();
  const [view, setView] = useState<View>({ response: 0, i: 0, j: 1, hold: [] });
  const [style, setStyle] = useState<Style>({ mm: 140, dpi: 300, title: true });
  const pending = useRef<Project>(undefined);
  const timer = useRef(0);

  const reset = (p: Project) => setView({ response: 0, i: 0, j: 1, hold: p.factors.map((f) => (f.min + f.max) / 2) });
  useEffect(() => {
    api.load(id).then((p) => {
      // Empty limits are stored as null; the forms use NaN.
      const q = { ...p, factors: p.factors.map((f) => ({ ...f, min: f.min ?? NaN, max: f.max ?? NaN })) };
      setProject(q); reset(q); setStep(q.runs.length ? 1 : 0);
    }, (e) => setError(e.message));
  }, [id]);

  const writing = useRef<Promise<void>>(undefined);
  const flush = useCallback(async () => {
    clearTimeout(timer.current);
    while (writing.current) await writing.current;
    const p = pending.current;
    if (!p) return;
    pending.current = undefined;
    writing.current = api.save(id, p).then(() => { if (!pending.current) setSaved("saved"); }, () => { pending.current ??= p; setSaved("failed"); });
    await writing.current;
    writing.current = undefined;
  }, [id]);
  const latest = useRef<Project>(undefined);
  latest.current = project;
  const change = useCallback((f: (p: Project) => Project) => {
    const next = f(latest.current!);
    latest.current = next;
    setProject(next);
    pending.current = next;
    setSaved("saving");
    clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, 500);
  }, [flush]);
  useEffect(() => {
    const warn = (e: BeforeUnloadEvent) => { if (pending.current) { flush(); e.preventDefault(); } };
    addEventListener("beforeunload", warn);
    window.opendoeFlush = async () => { await flush(); return !pending.current; };
    return () => { removeEventListener("beforeunload", warn); window.opendoeFlush = undefined; flush(); };
  }, [flush]);

  const [status, setStatus] = useState<RunStatus>();
  const [runError, setRunError] = useState("");
  const poll = useCallback(async () => {
    const before = latest.current;
    if (!before?.link || !before.runs.length || pending.current || writing.current) return;
    try {
      const s = await api.runs(id);
      // The answer is about the saved study, so it must not meet newer changes.
      if (latest.current !== before) return;
      setStatus(s); setRunError("");
      const next = mergeRuns(before, s);
      if (next !== before) change(() => next);
    } catch (e) { setRunError((e as Error).message); }
  }, [id, change]);
  const act = useCallback(async (action: "start" | "stop" | "collect", cases: number[] = []) => {
    if (action === "start") change((q) => clearRuns(q, cases));
    await flush();
    if (pending.current) throw new Error("The study could not be saved, so nothing was started.");
    await api.act(id, action, cases);
    await poll();
  }, [id, change, flush, poll]);
  const busy = status?.cases.some((c) => active(c.state)) ?? false, linked = Boolean(project?.link);
  useEffect(() => {
    if (!linked) return;
    poll();
    if (step !== 2 && !busy) return;
    const t = setInterval(poll, 1500);
    return () => clearInterval(t);
  }, [linked, step, busy, poll]);

  const p = project;
  useEffect(() => { setOptimum(undefined); }, [p?.runs, p?.terms, p?.goals, p?.fixed, p?.factors]);
  useEffect(() => {
    if (!p?.runs.length) return setOutcomes([]);
    let live = true;
    const t = setTimeout(() => api.analyze(p).then((o) => { if (live) { setOutcomes(o); setError(""); } }, (e) => live && setError(e.message)), 200);
    return () => { live = false; clearTimeout(t); };
  }, [p?.runs, p?.terms, p?.factors]);

  if (!p) return <main className="home">{error ? <><Note kind="error">{error}</Note><p><a href="#/">Back to your studies</a></p></> : <p>Opening…</p>}</main>;
  const usable = (i: number) => i === 0 || (p.runs.length > 0 && (i <= 3 || outcomes.some((o) => o.ok)));
  const ready = outcomes.length === p.responses.length;
  const response = Math.min(view.response, p.responses.length - 1), safeView = { ...view, response };

  return (
    <div className="app">
      <nav>
        <a href="#/" className="brand">openDOE</a>
        <ol>{steps.map((s, i) => <li key={s}><button aria-current={i === step ? "step" : undefined} disabled={!usable(i)} onClick={() => setStep(i)}><span>{i + 1}</span>{s}</button></li>)}</ol>
      </nav>
      <main>
        <div className="title">
          <input aria-label="Study name" value={p.name} onChange={(e) => { const name = e.target.value; change((q) => ({ ...q, name })); }} />
          <span className={`saved ${saved}`} role="status">{saved === "saved" ? "Saved" : saved === "saving" ? "Saving…" : <>Not saved. <button onClick={flush}>Try again</button></>}</span>
        </div>
        {p.sample && <Note>Sample data from made-up formulas, not real CFD results.</Note>}
        {error && <Note kind="error">{error}</Note>}
        {step === 0 && <Setup project={p} change={change} style={style} done={() => { reset(latest.current!); setStep(1); }} />}
        {step === 1 && <Cases project={p} change={change} />}
        {step === 2 && <Simulate id={id} project={p} change={change} flush={flush} status={status} error={runError} act={act} />}
        {step === 3 && <Model project={p} outcomes={outcomes} response={response} setResponse={(r) => setView({ ...view, response: r })} change={change} />}
        {step === 4 && ready && <Plots project={p} outcomes={outcomes} view={safeView} setView={setView} style={style} />}
        {step === 5 && ready && <Optimize project={p} outcomes={outcomes} optimum={optimum} setOptimum={setOptimum} change={change} style={style} />}
        {step === 6 && ready && <Export project={p} outcomes={outcomes} hold={view.hold} optimum={optimum} style={style} setStyle={setStyle} />}
      </main>
    </div>
  );
}
