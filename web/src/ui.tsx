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
  const box = useRef<HTMLInputElement>(null);
  const parse = (s: string) => { const t = s.trim().replace("−", "-"); return t === "" ? null : Number(t); };
  // An emptied field that the study fills with a default stays empty while it is being typed in, so "0" doesn't become "00".
  useEffect(() => { if (!Object.is(parse(text) ?? null, value === null || Number.isNaN(value) ? null : value) && !(text.trim() === "" && document.activeElement === box.current)) setText(shown); }, [shown]);
  const now = parse(text), bad = now !== null && !Number.isFinite(now);
  return (
    <input {...rest} ref={box} className={`num ${className}`} inputMode="decimal" aria-label={label} aria-invalid={bad} title={bad ? "Enter a number, with a point for decimals" : undefined}
      placeholder={placeholder} value={text}
      onChange={(e) => { setText(e.target.value); const v = parse(e.target.value); onChange(v === null || Number.isFinite(v) ? v : null); }} />
  );
}

const units: [string, string[]][] = [
  ["Angle", ["°", "rad"]],
  ["Temperature", ["°C", "K", "°F"]],
  ["Length", ["mm", "cm", "m", "km"]],
  ["Area", ["mm²", "cm²", "m²"]],
  ["Volume", ["mm³", "cm³", "L", "m³"]],
  ["Speed", ["m/s", "km/h", "rpm", "rad/s"]],
  ["Acceleration", ["m/s²"]],
  ["Flow", ["L/min", "L/s", "m³/h", "m³/s", "kg/s"]],
  ["Pressure and stress", ["Pa", "kPa", "MPa", "GPa", "bar"]],
  ["Force and torque", ["N", "kN", "N·m"]],
  ["Mass and density", ["g", "kg", "kg/m³"]],
  ["Time and frequency", ["s", "min", "h", "Hz"]],
  ["Energy and power", ["J", "kJ", "W", "kW", "W/m²"]],
  ["Heat transfer", ["W/(m·K)", "W/(m²·K)", "J/(kg·K)"]],
  ["Viscosity", ["Pa·s", "m²/s"]],
  ["Electrical", ["V", "A", "Ω"]],
  ["Ratio", ["%"]],
];

export function UnitInput({ value, onChange, label, placeholder }: { value: string; onChange: (v: string) => void; label: string; placeholder?: string }) {
  return (
    <span className="unit-pick">
      <input className="unit" aria-label={label} value={value} placeholder={placeholder} onChange={(e) => onChange(e.target.value)} />
      <select aria-label={`Choose ${label}`} title="Choose a unit" value="" onChange={(e) => onChange(e.target.value === "none" ? "" : e.target.value)}>
        <option value="" disabled hidden />
        <option value="none">No unit</option>
        {units.map(([group, list]) => <optgroup key={group} label={group}>{list.map((u) => <option key={u} value={u}>{u === "°" ? "° (degree)" : u}</option>)}</optgroup>)}
      </select>
    </span>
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
