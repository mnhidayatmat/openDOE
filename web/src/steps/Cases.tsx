import { useRef, useState } from "react";
import { api } from "../api.ts";
import { csv, download } from "../exporter.ts";
import { matchResults, type Cell } from "../match.ts";
import { fmt, kindName, label, type Project } from "../types.ts";
import { NumInput, Note } from "../ui.tsx";

export const caseTable = (p: Project) => ({
  header: ["Case", "Type", ...p.factors.map(label), ...p.responses.map(label)],
  rows: p.runs.map((r, i): Cell[] => [i + 1, kindName[r.kind], ...r.x, ...r.y]),
});

export function Cases({ project: p, change }: { project: Project; change: (f: (p: Project) => Project) => void }) {
  const file = useRef<HTMLInputElement>(null);
  const [message, setMessage] = useState<{ kind: "good" | "warn" | "error"; lines: string[] }>();
  const [extra, setExtra] = useState<(number | null)[]>();
  const done = p.runs.filter((r) => r.y.every((v) => v !== null)).length;
  const base = p.name.replace(/[^\w-]+/g, "-").replace(/^-|-$/g, "") || "study";

  const setY = (run: number, res: number, v: number | null) =>
    change((q) => ({ ...q, runs: q.runs.map((r, i) => (i === run ? { ...r, y: r.y.map((o, n) => (n === res ? v : o)) } : r)) }));
  const save = async (make: () => ReturnType<typeof download>) => {
    try { await make(); } catch (e) { setMessage({ kind: "error", lines: [(e as Error).message] }); }
  };
  const importFile = async (f: File) => {
    try {
      const m = matchResults(await api.sheetRead(f), p.factors, p.responses, p.runs);
      change((q) => ({ ...q, runs: m.runs }));
      setMessage({ kind: m.problems.length ? "warn" : "good", lines: [`${m.filled} results added${m.replaced ? `, ${m.replaced} replaced` : ""}.`, ...m.problems.slice(0, 8), ...(m.problems.length > 8 ? [`And ${m.problems.length - 8} more problems.`] : [])] });
    } catch (e) { setMessage({ kind: "error", lines: [(e as Error).message] }); }
  };
  const paste = (e: React.ClipboardEvent, run: number, res: number) => {
    const rows = e.clipboardData.getData("text").replace(/\r?\n$/, "").split(/\r?\n/).map((l) => l.split("\t"));
    if (rows.length === 1 && rows[0].length === 1) return;
    e.preventDefault();
    let skipped = 0;
    const runs = p.runs.map((r) => ({ ...r, y: [...r.y] }));
    rows.forEach((cells, a) => cells.forEach((c, b) => {
      const v = Number(c.trim());
      if (!runs[run + a] || res + b >= p.responses.length || (c.trim() !== "" && !Number.isFinite(v))) skipped++;
      else runs[run + a].y[res + b] = c.trim() === "" ? null : v;
    }));
    change((q) => ({ ...q, runs }));
    setMessage(skipped ? { kind: "warn", lines: [`${skipped} pasted cells were skipped because they were not numbers or fell outside the table.`] } : undefined);
  };
  const move = (e: React.KeyboardEvent, run: number, res: number) => {
    const d = e.key === "Enter" || e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const next = document.querySelector<HTMLInputElement>(`[data-cell="${run + d}-${res}"]`);
    next?.focus(); next?.select();
  };

  return (
    <>
      <header className="lead"><h2>Run these cases</h2><p>Type, paste or import the results, or let openDOE run the cases in the next step. {done} of {p.runs.length} cases finished.</p>
        <progress max={p.runs.length} value={done} aria-label="Finished cases" /></header>
      <div className="bar">
        <button onClick={() => save(async () => download(`${base}-cases.xlsx`, await api.sheetWrite({ title: p.name, ...caseTable(p), input_from: 2 + p.factors.length })))}>Export to Excel</button>
        <button onClick={() => save(() => { const t = caseTable(p); return download(`${base}-cases.csv`, csv(t.header, t.rows), "text/csv"); })}>Export to CSV</button>
        <button onClick={() => file.current?.click()}>Import results</button>
        <input ref={file} type="file" hidden accept=".xlsx,.xls,.ods,.csv,.txt" aria-label="Results file" onChange={(e) => { const f = e.target.files?.[0]; if (f) importFile(f); e.target.value = ""; }} />
        <button onClick={() => setExtra(p.factors.map(() => null))}>Add a case</button>
      </div>
      {message && <Note kind={message.kind}>{message.lines.map((l, i) => <p key={i}>{l}</p>)}</Note>}
      {extra && <Note>
        <div className="inline">{p.factors.map((f, i) => <label key={i}>{label(f)} <NumInput label={`New case ${f.name}`} value={extra[i]} onChange={(v) => setExtra(extra.map((o, n) => (n === i ? v : o)))} /></label>)}
          <button className="primary" disabled={extra.some((v) => v === null)} onClick={() => { change((q) => ({ ...q, runs: [...q.runs, { kind: "added", fit: true, x: extra as number[], y: q.responses.map(() => null) }] })); setExtra(undefined); }}>Add case</button>
          <button onClick={() => setExtra(undefined)}>Cancel</button></div>
        {extra.some((v, i) => v !== null && (v < p.factors[i].min || v > p.factors[i].max)) && <p>This case is outside your limits.</p>}
      </Note>}
      <div className="scroll"><table className="cases">
        <thead><tr><th>Case</th><th>Type</th>{p.factors.map((f, i) => <th key={i} className="r">{label(f)}</th>)}{p.responses.map((r, i) => <th key={i} className="r res">{label(r)}</th>)}<th>In fit</th><th /></tr></thead>
        <tbody>{p.runs.map((r, i) => (
          <tr key={i} className={r.kind}>
            <td>{i + 1}</td><td><i className={`dot ${r.kind}`} />{kindName[r.kind]}</td>
            {r.x.map((v, n) => {
              const f = p.factors[n], tol = (f.max - f.min) * 1e-4;
              const level = Math.abs(v - f.min) < tol ? "min" : Math.abs(v - f.max) < tol ? "max" : Math.abs(v - (f.min + f.max) / 2) < tol ? "centre" : v < f.min || v > f.max ? "outside" : "";
              return <td key={n} className="r">{fmt(v, 6)}{level && <small className={level}>{level}</small>}</td>;
            })}
            {r.y.map((v, n) => <td key={n} className="r res"><NumInput label={`Case ${i + 1} ${p.responses[n].name}`} value={v} onChange={(q) => setY(i, n, q)} data-cell={`${i}-${n}`} onKeyDown={(e) => move(e, i, n)} onPaste={(e) => paste(e, i, n)} /></td>)}
            <td><input type="checkbox" aria-label={`Use case ${i + 1} in the fit`} checked={r.fit} onChange={(e) => { const fit = e.target.checked; change((q) => ({ ...q, runs: q.runs.map((o, m) => (m === i ? { ...o, fit } : o)) })); }} /></td>
            <td>{(r.kind === "added" || r.kind === "confirm") && <button className="quiet" aria-label={`Remove case ${i + 1}`} onClick={() => change((q) => ({ ...q, runs: q.runs.filter((_, m) => m !== i) }))}>Remove</button>}</td>
          </tr>))}</tbody>
      </table></div>
    </>
  );
}
