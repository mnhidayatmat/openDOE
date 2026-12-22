import { useEffect, useRef, useState, type ReactNode } from "react";
import { styled, type Figure } from "./figures.ts";
import { exportFigure, type Format, type Style } from "./exporter.ts";
import { plotly } from "./plotly.ts";

export function NumInput({ value, onChange, label, placeholder, className = "", ...rest }: {
  value: number | null; onChange: (v: number | null) => void; label: string; placeholder?: string; className?: string;
  onKeyDown?: React.KeyboardEventHandler<HTMLInputElement>; onPaste?: React.ClipboardEventHandler<HTMLInputElement>; "data-cell"?: string;
}) {
  const shown = value === null || Number.isNaN(value) ? "" : String(value);
  const [text, setText] = useState(shown);
  const parse = (s: string) => { const t = s.trim().replace("−", "-"); return t === "" ? null : Number(t); };
  useEffect(() => { if (!Object.is(parse(text) ?? null, value === null || Number.isNaN(value) ? null : value)) setText(shown); }, [shown]);
  const now = parse(text), bad = now !== null && !Number.isFinite(now);
  return (
    <input {...rest} className={`num ${className}`} inputMode="decimal" aria-label={label} aria-invalid={bad} title={bad ? "Enter a number, with a point for decimals" : undefined}
      placeholder={placeholder} value={text}
      onChange={(e) => { setText(e.target.value); const v = parse(e.target.value); onChange(v === null || Number.isFinite(v) ? v : null); }} />
  );
}

export function Note({ kind = "info", children }: { kind?: "info" | "warn" | "error" | "good"; children: ReactNode }) {
  return <div className={`note ${kind}`} role={kind === "error" ? "alert" : undefined}>{children}</div>;
}

export function Tabs({ items, value, onChange, label }: { items: string[]; value: number; onChange: (i: number) => void; label: string }) {
  if (items.length < 2) return null;
  return (
    <div className="tabs" role="group" aria-label={label}>
      {items.map((t, i) => <button key={i} aria-pressed={i === value} onClick={() => onChange(i)}>{t}</button>)}
    </div>
  );
}

const formats: [Format, string][] = [["png", "PNG"], ["tiff", "TIFF"], ["svg", "SVG"], ["pdf", "PDF"], ["html", "Interactive HTML"], ["csv", "Data (CSV)"]];

export function Plot({ figure, style, height = 430 }: { figure: Figure; style: Style; height?: number }) {
  const box = useRef<HTMLDivElement>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    plotly().then((P) => {
      if (!live || !box.current) return;
      return P.react(box.current, structuredClone(figure.data), { ...styled(figure, { font: 12.5, title: false }), uirevision: figure.id }, { responsive: true, displayModeBar: false });
    }).catch((e) => live && setError(String(e.message ?? e)));
    return () => { live = false; };
  }, [figure]);
  useEffect(() => {
    const el = box.current;
    return () => { if (el) plotly().then((P) => P.purge(el)); };
  }, []);
  const save = async (format: Format) => {
    setBusy(true); setError("");
    try { await exportFigure(figure, format, style); } catch (e) { setError((e as Error).message); }
    setBusy(false);
  };
  return (
    <figure className="plot">
      <figcaption>
        <div><h3>{figure.title}</h3>{figure.note && <p>{figure.note}</p>}</div>
        <select aria-label={`Export ${figure.title}`} disabled={busy} value="" onChange={(e) => save(e.target.value as Format)}>
          <option value="" disabled>{busy ? "Exporting…" : "Export"}</option>
          {formats.map(([f, n]) => <option key={f} value={f}>{n}</option>)}
        </select>
      </figcaption>
      {error && <Note kind="error">{error}</Note>}
      <div ref={box} style={{ height }} />
    </figure>
  );
}
