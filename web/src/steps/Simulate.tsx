import { useEffect, useRef, useState } from "react";
import { api } from "../api.ts";
import { active, chosen, duration, ident, namesIn, newOutput, pattern, pickText, remaining, sameSpot, textNumbers } from "../link.ts";
import { fmt, kindName, label, type CaseStatus, type Inspection, type Link, type Output, type Places, type Preview, type Project, type RunStatus, type Solver } from "../types.ts";
import { NumInput, Note, Tabs } from "../ui.tsx";

type Change = (f: (p: Project) => Project) => void;
type Edit = (v: Partial<Link>) => void;
type Act = (action: "start" | "stop" | "collect", cases?: number[]) => Promise<void>;

const solverName: Record<Solver, string> = { openfoam: "OpenFOAM", openflow: "openFLOW", scflow: "scFLOW" };
const solverText: Record<Solver, string> = {
  openfoam: "A case folder with 0, constant and system.",
  openflow: "A folder with a .sph case file.",
  scflow: "A folder with the .sph and .gph files that scFLOW made.",
};
const stateName: Record<CaseStatus["state"], string> = {
  none: "Not run", queued: "Waiting", running: "Running", reading: "Reading results", prepared: "Folder ready", done: "Finished", failed: "Failed", stopped: "Stopped",
};
const message = (e: unknown) => (e as Error).message;

export function Simulate({ id, project: p, change, flush, status, error, act }: {
  id: string; project: Project; change: Change; flush: () => Promise<void>; status?: RunStatus; error: string; act: Act;
}) {
  const [tab, setTab] = useState(p.link?.template ? 2 : 0);
  const [places, setPlaces] = useState<Places>();
  const [failure, setFailure] = useState("");
  const link = p.link;
  const loadPlaces = () => api.places().then(setPlaces, (e) => setFailure(message(e)));
  useEffect(() => { loadPlaces(); }, []);
  const edit: Edit = (v) => change((q) => ({ ...q, link: { ...q.link!, ...v } }));

  if (p.sample) return <><header className="lead"><h2>Run the cases with your solver</h2></header><Note>The sample study holds made-up results, so it has no simulation to run. Open an example from the start page, or make your own study.</Note></>;
  const choose = (solver: Solver) => change((q) => ({
    ...q, link: {
      template: "", marks: [], run: "", after: "", parallel: 1, minutes: null, outputs: q.responses.map(() => null),
      ...(q.link?.solver === solver ? q.link : {}), solver, remote: places ? !places[solver] : false,
    },
  }));
  return (
    <>
      <header className="lead"><h2>Run the cases with your solver</h2><p>openDOE copies your prepared case, fills in the variables, runs it and reads the results.</p></header>
      {(failure || error) && <Note kind="error">{failure || error}</Note>}
      {!link ? <Solvers places={places} choose={choose} /> : <>
        <Tabs items={["Case", "Variables", "Run", "Results"]} value={tab} onChange={setTab} label="Parts of the simulation setup" />
        {tab === 0 && <CaseFolder link={link} edit={edit} places={places} loadPlaces={loadPlaces} choose={choose} next={() => setTab(1)} />}
        {tab === 1 && <Variables project={p} link={link} edit={edit} next={() => setTab(2)} />}
        {tab === 2 && <Runs id={id} project={p} link={link} edit={edit} places={places} status={status} act={act} results={() => setTab(3)} />}
        {tab === 3 && <Results id={id} project={p} link={link} edit={edit} flush={flush} status={status} act={act} run={() => setTab(2)} />}
      </>}
    </>
  );
}

function Solvers({ places, link, choose }: { places?: Places; link?: Link; choose: (s: Solver) => void }) {
  return (
    <section><h3>Solver</h3><div className="choices">{(Object.keys(solverName) as Solver[]).map((s) => (
      <label key={s} className={link?.solver === s ? "on" : ""}>
        <input type="radio" name="solver" checked={link?.solver === s} disabled={!places} onChange={() => choose(s)} />
        <span><b>{solverName[s]}</b>{solverText[s]} {places && (places[s] ? "Found on this computer." : "Not found on this computer.")}</span>
      </label>))}</div></section>
  );
}

function CaseFolder({ link, edit, places, loadPlaces, choose, next }: { link: Link; edit: Edit; places?: Places; loadPlaces: () => void; choose: (s: Solver) => void; next: () => void }) {
  const [found, setFound] = useState<Inspection>();
  const [error, setError] = useState("");
  const [browse, setBrowse] = useState<Awaited<ReturnType<typeof api.folders>>>();
  const [typed, setTyped] = useState(link.template);
  const [place, setPlace] = useState<string>();
  useEffect(() => { setTyped(link.template); }, [link.template]);
  useEffect(() => {
    setFound(undefined); setError("");
    if (!link.template) return;
    let live = true;
    api.inspect(link).then((f) => { if (live) setFound(f); }, (e) => live && setError(message(e)));
    return () => { live = false; };
  }, [link.template, link.solver]);
  const use = async (template: string) => {
    setBrowse(undefined); setError("");
    if (!template || template === link.template) return;
    try {
      const f = await api.inspect({ solver: link.solver, template });
      edit({ template, run: f.run, after: f.after, marks: [] });
    } catch (e) { setError(message(e)); }
  };
  const open = (path: string) => api.folders(path).then((f) => { setBrowse(f); setError(""); }, (e) => setError(message(e)));
  const where = places?.[link.solver];
  const save = async (key: string, value: string) => {
    try { await api.setPlace(key, value); setPlace(undefined); setError(""); loadPlaces(); } catch (e) { setError(message(e)); }
  };
  return (
    <>
      <Solvers places={places} link={link} choose={choose} />
      <section>
        {places && <p className="hint">{where ? <>{solverName[link.solver]} is at <code>{where}</code>.</> : <>{solverName[link.solver]} was not found on this computer.</>}{" "}
          {place === undefined && <button className="link" onClick={() => setPlace(where ?? "")}>{where ? "Use another one" : "Set where it is"}</button>}</p>}
        {place !== undefined && <div className="bar"><input type="text" className="wide" aria-label={`Folder of ${solverName[link.solver]}`} value={place} onChange={(e) => setPlace(e.target.value)} />
          <button onClick={() => save(link.solver, place)}>Save</button>{places?.set[link.solver] && <button onClick={() => save(link.solver, "")}>Find it again</button>}<button onClick={() => setPlace(undefined)}>Cancel</button></div>}
        {link.solver === "scflow" && places && !places.openflow && <p className="hint">openFLOW reads the scFLOW result files. It was not found, so put a command from your own post-processor in "Commands after the run".</p>}
        <div className="choices">
          <label className={link.remote ? "" : "on"}><input type="radio" name="where" checked={!link.remote} onChange={() => edit({ remote: false })} /><span><b>Run on this computer</b>openDOE starts each case and reads the results.</span></label>
          <label className={link.remote ? "on" : ""}><input type="radio" name="where" checked={link.remote} onChange={() => edit({ remote: true })} /><span><b>Run on another computer</b>openDOE makes the folders and one script that runs them all. Copy them back afterwards.</span></label>
        </div>
      </section>
      <section>
        <h3>Your prepared case</h3>
        <p className="hint">Choose the folder of one case that already works. openDOE works on copies and never changes it.</p>
        <div className="bar wide"><input type="text" className="wide" aria-label="Case folder" value={typed} placeholder="Full path of the folder" onChange={(e) => setTyped(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") use(typed.trim()); }} />
          <button onClick={() => open(link.template || "")}>Browse</button>{typed.trim() !== link.template && <button className="primary" onClick={() => use(typed.trim())}>Use this folder</button>}</div>
        {browse && <><div className="bar"><button className="primary" onClick={() => use(browse.path)}>Use this folder</button><button disabled={!browse.parent} onClick={() => open(browse.parent!)}>Up</button><button onClick={() => setBrowse(undefined)}>Cancel</button><code>{browse.path}</code></div>
          <ul className="folders" aria-label="Folders">{browse.folders.length ? browse.folders.map((f) => <li key={f.path}><button onClick={() => open(f.path)}>{f.name}</button></li>) : <li className="hint">No folders inside.</li>}</ul></>}
        {error && <Note kind="error">{error}</Note>}
        {found?.problem && <Note kind="warn">{found.problem}</Note>}
      </section>
      {link.template && <section>
        <h3>Commands</h3>
        <label className="field"><span>Run the simulation</span><textarea rows={Math.max(3, link.run.split("\n").length + 1)} spellCheck={false} value={link.run} onChange={(e) => edit({ run: e.target.value })} /></label>
        <label className="field"><span>Commands after the run</span><textarea rows={Math.max(2, link.after.split("\n").length + 1)} spellCheck={false} value={link.after} onChange={(e) => edit({ after: e.target.value })} /></label>
        <p className="hint">One command on each line, run inside the copied case. A case stops at the first command that fails.{link.solver === "scflow" && <> The run command is for Cradle CFD 2025.1; other versions may name the program differently.</>}</p>
        <button className="primary" onClick={next}>Link the variables</button>
      </section>}
    </>
  );
}

function Variables({ project: p, link, edit, next }: { project: Project; link: Link; edit: Edit; next: () => void }) {
  const [files, setFiles] = useState<string[]>();
  const [written, setWritten] = useState<Inspection["formulas"]>([]);
  const [file, setFile] = useState(link.marks[0]?.file ?? "");
  const [lines, setLines] = useState<Awaited<ReturnType<typeof api.caseFile>>>();
  const [error, setError] = useState("");
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!link.template) return;
    api.inspect(link).then((f) => {
      setFiles(f.files);
      setWritten(f.formulas);
      setFile((now) => (now && f.files.includes(now) ? now : f.files.find((x) => /(^0(\.orig)?\/U|\.sph)$/.test(x)) ?? f.files[0] ?? ""));
    }, (e) => setError(message(e)));
  }, [link.template, link.solver]);
  useEffect(() => {
    setLines(undefined);
    if (!file) return;
    let live = true;
    api.caseFile(link.template, file).then((l) => { if (live) { setLines(l); setError(""); } }, (e) => live && setError(message(e)));
    return () => { live = false; };
  }, [file, link.template]);
  const first = link.marks.find((m) => m.file === file)?.line;
  useEffect(() => { if (lines && first !== undefined && box.current) box.current.scrollTop = Math.max(0, first - 4) * 22; }, [lines]);
  if (!link.template) return <Note>Choose the folder of your prepared case first.</Note>;

  const names = p.factors.map((f) => ident(f.name));
  const inCommands = [...`${link.run}\n${link.after}`.matchAll(/\{\{(.*?)\}\}/g)].map((m) => m[1]);
  const spots = [...link.marks.map((m) => [m.file, [m.expr]] as const), ...written, ["the commands", inCommands] as const];
  const places = (name: string) => [...new Set(spots.flatMap(([f, all]) => (all.some((e) => namesIn(e).includes(name.toLowerCase())) ? [f] : [])))];
  const toggle = (line: number, index: number, old: string) => {
    const spot = { file, line, index };
    if (link.marks.some((m) => sameSpot(m, spot))) return edit({ marks: link.marks.filter((m) => !sameSpot(m, spot)) });
    const expr = names.find((n) => !places(n).length) ?? names[0];
    edit({ marks: [...link.marks, { ...spot, old, expr }] });
  };
  return (
    <>
      <section>
        <h3>Where the variables go</h3>
        <div className="scroll"><table><thead><tr><th>Variable</th><th>Name in formulas</th><th>Linked in</th></tr></thead>
          <tbody>{p.factors.map((f, i) => <tr key={i}><td>{label(f)}</td><td><code>{names[i]}</code></td><td>{places(names[i]).join(", ") || "Not yet"}</td></tr>)}</tbody></table></div>
        {link.marks.length > 0 && <div className="scroll"><table className="form"><thead><tr><th>File</th><th>Line</th><th>Now</th><th>openDOE writes</th><th /></tr></thead>
          <tbody>{link.marks.map((m, i) => <tr key={i}><td><button className="link" onClick={() => setFile(m.file)}>{m.file}</button></td><td>{m.line + 1}</td><td><code>{m.old}</code></td>
            <td><input type="text" list="names" className="mono" aria-label={`Formula for ${m.file} line ${m.line + 1}`} value={m.expr} onChange={(e) => edit({ marks: link.marks.map((o, n) => (n === i ? { ...o, expr: e.target.value } : o)) })} /></td>
            <td><button className="quiet" aria-label={`Remove link ${i + 1}`} onClick={() => edit({ marks: link.marks.filter((_, n) => n !== i) })}>Remove</button></td></tr>)}</tbody></table>
          <datalist id="names">{names.map((n) => <option key={n} value={n} />)}</datalist></div>}
        <p className="hint">Formulas work too, such as <code>{names[0]} / 1000</code> or <code>{names[0]} * cosd(30)</code>. For anything else, such as the geometry, write <code>{`{{${names[0]}}}`}</code> in a text file of your case or in a command.</p>
      </section>
      <section>
        <h3>Click a number to link it</h3>
        {files && <select aria-label="Case file" className="wide" value={file} onChange={(e) => setFile(e.target.value)}>{files.map((f) => <option key={f}>{f}</option>)}</select>}
        {error && <Note kind="error">{error}</Note>}
        {lines && <div className="listing" ref={box} tabIndex={0} role="group" aria-label={`Contents of ${file}`}>{lines.map((l, n) => {
          let at = 0;
          return <div key={n}><i>{n + 1}</i>{l.numbers.map(([a, b], k) => {
            const before = l.text.slice(at, a), text = l.text.slice(a, b);
            at = b;
            return <span key={k}>{before}<button aria-pressed={link.marks.some((m) => sameSpot(m, { file, line: n, index: k }))} aria-label={`Line ${n + 1}: ${text}`} onClick={() => toggle(n, k, text)}>{text}</button></span>;
          })}{l.text.slice(at)}</div>;
        })}</div>}
        <button className="primary" onClick={next}>Go to the runs</button>
      </section>
    </>
  );
}

function Runs({ id, project: p, link, edit, places, status, act, results }: { id: string; project: Project; link: Link; edit: Edit; places?: Places; status?: RunStatus; act: Act; results: () => void }) {
  const [error, setError] = useState("");
  const [sending, setSending] = useState(false);
  const [log, setLog] = useState<{ run: number; text: string }>();
  const logBox = useRef<HTMLPreElement>(null);
  const go = async (action: "start" | "stop" | "collect", cases: number[] = []) => {
    setSending(true); setError("");
    try { await act(action, cases); } catch (e) { setError(message(e)); }
    setSending(false);
  };
  const busy = status?.cases.some((c) => active(c.state)) ?? false;
  const logRun = log?.run, logLive = logRun !== undefined && active(status?.cases[logRun]?.state ?? "none");
  useEffect(() => {
    if (logRun === undefined) return;
    const load = () => api.log(id, logRun).then((text) => setLog((l) => (l?.run === logRun ? { run: logRun, text } : l)), (e) => setError(message(e)));
    load();
    if (!logLive) return;
    const t = setInterval(load, 1500);
    return () => clearInterval(t);
  }, [id, logRun, logLive]);
  useEffect(() => { if (logBox.current) logBox.current.scrollTop = logBox.current.scrollHeight; }, [log?.text]);
  if (!link.template) return <Note>Choose the folder of your prepared case first.</Note>;
  if (!status) return <p>Opening…</p>;
  const left = remaining(p, status), done = status.cases.filter((c) => c.state === "done" && !c.outdated).length;
  const first = left.find((i) => p.runs[i].kind === "center") ?? left[0];
  const old = status.cases.filter((c, i) => c.outdated && p.runs[i].sim).length;
  const missing = p.responses.filter((_, i) => !chosen(link.outputs[i])).map((r) => r.name);
  const collectable = status.cases.flatMap((c, i) => (c.state === "prepared" || c.state === "done" || (link.remote && c.state === "failed") ? [i] : []));
  const prepared = status.cases.some((c) => c.state === "prepared");
  const verb = link.remote ? "Prepare" : "Run";
  return (
    <>
      <section>
        <p>{done} of {p.runs.length} cases simulated.{link.remote ? "" : done === 0 && !busy ? " Start with one case to check the setup." : ""}</p>
        <progress max={p.runs.length} value={done} aria-label="Simulated cases" />
        <div className="bar">
          {!link.remote && done === 0 && first !== undefined && !busy && <button className="primary" disabled={sending} onClick={() => go("start", [first])}>Run case {first + 1} first</button>}
          {left.length > 0 && <button className={link.remote || done > 0 ? "primary" : ""} disabled={sending} onClick={() => go("start", left)}>{verb} {left.length === 1 ? "the last case" : `${left.length === p.runs.length ? "all" : "the other"} ${left.length} cases`}</button>}
          {busy && <button className="danger" onClick={() => go("stop")}>Stop</button>}
          {collectable.length > 0 && !busy && <button disabled={sending} onClick={() => go("collect", collectable)}>{prepared ? "Read the results" : "Read the results again"}</button>}
        </div>
        {!link.remote && <div className="inline"><label>Cases at a time <NumInput label="Cases at a time" value={link.parallel} onChange={(v) => edit({ parallel: Math.min(64, Math.max(1, Math.round(v ?? 1))) })} /></label>
          <label>Time limit for each case (minutes) <NumInput label="Time limit in minutes" placeholder="none" value={link.minutes} onChange={(v) => edit({ minutes: v && v > 0 ? v : null })} /></label></div>}
        <p className="hint">The cases are in <code>{status.dir}</code>.{places && link.solver === "openfoam" && status.dir.includes(" ") && " OpenFOAM can't work in a folder with spaces."}</p>
        {prepared && <Note><p>Copy this folder to the other computer. Start <code>{link.solver === "scflow" ? "run-all.bat" : link.solver === "openflow" ? "run-all.sh or run-all.bat" : "run-all.sh"}</code> there, copy the folder back to the same place, then choose Read the results.</p></Note>}
        {error && <Note kind="error">{error}</Note>}
        {status.problem && <Note kind="error">{status.problem}</Note>}
        {old > 0 && <Note kind="warn">{old} {old === 1 ? "result comes" : "results come"} from an earlier setup. Run {old === 1 ? "that case" : "those cases"} again before you use the model.</Note>}
        {done > 0 && missing.length > 0 && <Note kind="warn"><p>openDOE doesn't know yet where to read {missing.join(", ")}.</p><button onClick={results}>Choose the results</button></Note>}
      </section>
      {log && <section><div className="row"><h3>Log of case {log.run + 1}</h3><button onClick={() => setLog(undefined)}>Close</button></div><pre className="log" ref={logBox} tabIndex={0}>{log.text || "Nothing here yet."}</pre></section>}
      <div className="scroll"><table className="states">
        <thead><tr><th>Case</th><th>Type</th>{p.factors.map((f, i) => <th key={i} className="r">{label(f)}</th>)}<th>Simulation</th><th>Time</th>{p.responses.map((r, i) => <th key={i} className="r">{label(r)}</th>)}<th /><th>Message</th></tr></thead>
        <tbody>{p.runs.map((r, i) => {
          const c = status.cases[i];
          if (!c) return null;
          const on = active(c.state);
          return <tr key={i}><td>{i + 1}</td><td>{kindName[r.kind]}</td>{r.x.map((v, n) => <td key={n} className="r">{fmt(v, 6)}</td>)}
            <td className={`state ${c.state}`}>{c.outdated ? "Earlier setup" : stateName[c.state]}</td>
            <td>{c.state === "running" || c.state === "reading" ? duration(Date.now() - c.started) : c.started && c.finished && c.state !== "prepared" && !link.remote ? duration(c.finished - c.started) : ""}</td>
            {r.y.map((v, n) => <td key={n} className="r">{fmt(v)}</td>)}
            <td style={{ whiteSpace: "nowrap" }}>{!on && c.state !== "none" && <button className="quiet" disabled={sending} aria-label={`${verb} case ${i + 1} again`} onClick={() => go("start", [i])}>{verb} again</button>}
              {c.state === "none" && <button className="quiet" disabled={sending} aria-label={`${verb} case ${i + 1}`} onClick={() => go("start", [i])}>{verb}</button>}
              {c.state !== "none" && c.state !== "queued" && c.state !== "prepared" && <button className="quiet" aria-label={`Log of case ${i + 1}`} onClick={() => setLog({ run: i, text: "" })}>Log</button>}</td>
            <td className="msg">{[c.message, ...c.warnings].filter(Boolean).join(" ")}</td></tr>;
        })}</tbody>
      </table></div>
    </>
  );
}

function Results({ id, project: p, link, edit, flush, status, act, run }: { id: string; project: Project; link: Link; edit: Edit; flush: () => Promise<void>; status?: RunStatus; act: Act; run: () => void }) {
  const [files, setFiles] = useState<string[]>();
  const [error, setError] = useState("");
  const from = status?.cases.findIndex((c) => c.state === "done") ?? -1;
  const stamp = status?.cases[from]?.finished;
  useEffect(() => {
    if (from < 0) return;
    let live = true;
    flush().then(() => api.resultFiles(id, from)).then((f) => live && setFiles([...new Set(f.map((x) => pattern(x, link.solver)))]), (e) => live && setError(message(e)));
    return () => { live = false; };
  }, [id, from, stamp, link.solver]);
  if (from < 0) return <Note><p>Finish one case first. Then you can point at the numbers you need in its result files.</p><button onClick={run}>Go to the runs</button></Note>;
  const stale = status!.cases.flatMap((c, i) => (c.message?.includes("Read the results again") ? [i] : []));
  return (
    <>
      <p className="hint">Point at each result in the files of case {from + 1}. openDOE reads the same place in every case.</p>
      {error && <Note kind="error">{error}</Note>}
      {files && p.responses.map((r, i) => <Picker key={i} id={id} run={from} stamp={stamp} name={label(r)} files={files} output={link.outputs[i] ?? null}
        set={(o) => edit({ outputs: p.responses.map((_, n) => (n === i ? o : link.outputs[n] ?? null)) })} />)}
      <section><h3>Commands after the run</h3>
        <label className="field"><textarea aria-label="Commands after the run" rows={Math.max(2, link.after.split("\n").length + 1)} spellCheck={false} value={link.after} onChange={(e) => edit({ after: e.target.value })} /></label>
        <p className="hint">Use these to write a number into a file that openDOE can read.{link.solver !== "openfoam" && <> For example <code>openflow-post duct.fph --average inlet PRES &gt; report.txt</code>, with the names of your own file and region.</>}</p>
        {stale.length > 0 && <button onClick={() => act("collect", stale).catch((e) => setError(message(e)))}>Read the results again</button>}</section>
      <button className="primary" onClick={run}>Go to the runs</button>
    </>
  );
}

function Picker({ id, run, stamp, name, files, output: o, set }: { id: string; run: number; stamp?: number; name: string; files: string[]; output: Output | null; set: (o: Output | null) => void }) {
  const [view, setView] = useState<Preview>();
  const [error, setError] = useState("");
  const picked = chosen(o);
  const [open, setOpen] = useState(!picked);
  const key = JSON.stringify(o);
  useEffect(() => {
    if (!o) return setView(undefined);
    let live = true;
    const t = setTimeout(() => api.preview(id, run, o).then((v) => { if (live) { setView(v); setError(""); } }, (e) => { if (live) { setView(undefined); setError(message(e)); } }), 150);
    return () => { live = false; clearTimeout(t); };
  }, [id, run, key, stamp]);
  // Only the last match counts, so the end of the file is the useful part.
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => { if (box.current) box.current.scrollTop = box.current.scrollHeight; }, [view?.tail, o?.read, open]);
  const patch = (v: Partial<Output>) => set({ ...o!, ...v });
  return (
    <section>
      <div className="row"><h3>{name}{view && picked && view.value !== null && <>: {fmt(view.value, 6)}</>}</h3>{o && <button className="quiet" aria-expanded={open} onClick={() => setOpen(!open)}>{open ? "Hide" : "Change"}</button>}</div>
      {error && <Note kind="error">{error}</Note>}
      {o && picked && view?.problem && <Note kind="error">{name} could not be read: {view.problem}.</Note>}
      {open && <>
        <select className="wide" aria-label={`File with ${name}`} value={o?.file ?? ""} onChange={(e) => set(e.target.value ? newOutput(e.target.value) : null)}>
          <option value="">Not read from a file</option>{o && !files.includes(o.file) && <option>{o.file}</option>}{files.map((f) => <option key={f}>{f}</option>)}</select>
        {o && <div className="inline"><label>Read <select value={o.read} onChange={(e) => patch({ read: e.target.value as Output["read"], column: 1 })}><option value="table">a column of a table</option><option value="text">a number in text</option></select></label>
          {o.read === "table" && <label>Mean of the last rows <NumInput label={`Rows for ${name}`} value={o.rows} onChange={(v) => patch({ rows: Math.max(1, Math.round(v ?? 1)) })} /></label>}
          <label>Convert <input type="text" className="mono" aria-label={`Conversion of ${name}`} placeholder="value * 1.2" value={o.convert} onChange={(e) => patch({ convert: e.target.value })} /></label></div>}
        {o?.read === "table" && view && (view.columns.length ? <><p className="hint">Last of {view.rows} rows. Click the number you need.</p><div className="scroll"><table><thead><tr>{view.columns.map(([, , h], i) => <th key={i}>{h ?? `Column ${i + 1}`}</th>)}</tr></thead>
          <tbody><tr>{view.columns.map(([v, text], i) => <td key={i}><button className="pick" disabled={v === null} aria-pressed={o.column === i + 1} onClick={() => patch({ column: i + 1 })}>{text}</button></td>)}</tr></tbody></table></div></> : <p className="hint">This file has no rows of numbers. Try "a number in text".</p>)}
        {o?.read === "text" && view && <>{o.find && <p className="hint">Reads number {o.column} after the last <code>{o.find}</code>.</p>}
          <div className="listing" ref={box} tabIndex={0} role="group" aria-label={`End of ${view.file}`}>{view.tail.split("\n").map((l, n) => {
            let at = 0;
            return <div key={n}>{textNumbers(l).map((m, k) => {
              const before = l.slice(at, m.at), pick = pickText(l, k);
              at = m.at + m.text.length;
              return <span key={k}>{before}<button disabled={!pick} aria-pressed={pick?.find === o.find && pick?.column === o.column} onClick={() => pick && patch(pick)}>{m.text}</button></span>;
            })}{l.slice(at)}</div>;
          })}</div></>}
      </>}
    </section>
  );
}
