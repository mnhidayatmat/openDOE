import { strToU8, zip, type AsyncZippable } from "fflate";
import { api } from "./api.ts";
import { styled, type Figure } from "./figures.ts";
import type { Cell } from "./match.ts";
import { plotly, plotlySource } from "./plotly.ts";

export type Format = "png" | "tiff" | "svg" | "pdf" | "html" | "csv";
export interface Style { mm: number; dpi: number; title: boolean }

const POINT = 96 / 72;

export function csv(header: string[], rows: Cell[][]): string {
  const cell = (v: Cell) => {
    if (typeof v === "number") return String(v);
    const s = String(v ?? "");
    // A leading = + - @ would run as a formula in Excel.
    const t = /^[=+\-@\t\r]/.test(s) ? `'${s}` : s;
    return /[",\n\r]/.test(t) ? `"${t.replaceAll('"', '""')}"` : t;
  };
  return "\ufeff" + [header, ...rows].map((r) => r.map(cell).join(",")).join("\r\n") + "\r\n";
}

/** Returns where the file went, or null if the user cancelled. */
export async function download(name: string, data: Uint8Array | string, type = "application/octet-stream"): Promise<string | null> {
  if (window.opendoeDesktop) return api.saveFile(name, data as BodyInit);
  const url = URL.createObjectURL(new Blob([data as BlobPart], { type }));
  const a = Object.assign(document.createElement("a"), { href: url, download: name });
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
  return "your downloads";
}

const bytes = (dataUrl: string) => Uint8Array.from(atob(dataUrl.slice(dataUrl.indexOf(",") + 1)), (c) => c.charCodeAt(0));

function size(f: Figure, s: Style) {
  const width = Math.round((s.mm / 25.4) * 96);
  const bars = f.data[0]?.type === "bar" ? f.table.rows.length * 14 + 150 : 0;
  return { width, height: Math.max(bars, Math.round(width * (f.is3d ? 0.85 : f.layout.grid?.rows > 1 ? 1.05 : 0.75))) };
}

/** Draws the figure off screen at its printed size, so text stays 8 to 9 pt whatever the resolution. */
async function image(f: Figure, s: Style, kind: "png" | "svg"): Promise<string> {
  const P = await plotly(), { width, height } = size(f, s), scale = s.dpi / 96;
  const div = document.createElement("div");
  div.style.cssText = `position:fixed;left:-20000px;top:0;width:${width}px;height:${height}px`;
  document.body.append(div);
  try {
    const layout = styled(f, { width, height, font: (s.mm < 120 ? 8 : 9) * POINT, title: s.title });
    await P.newPlot(div, structuredClone(f.data), layout, { staticPlot: true, plotGlPixelRatio: Math.min(scale, 6) });
    return await P.toImage(div, { format: kind, width, height, scale: kind === "png" ? scale : 1 });
  } finally {
    P.purge(div);
    div.remove();
  }
}

const svgText = (url: string) => decodeURIComponent(url.slice(url.indexOf(",") + 1));

export async function interactive(figures: Figure[], heading: string): Promise<string> {
  const json = JSON.stringify(figures.map((f) => ({ data: f.data, layout: styled(f, { font: 13, title: true }) }))).replaceAll("<", "\\u003c");
  const text = heading.replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" })[c]!);
  const lib = (await plotlySource()).replaceAll("</script", "<\\/script");
  return `<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>${text}</title>
<style>body{background:#fff;font:15px Arial,sans-serif;color:#1d2b33;margin:24px auto;max-width:1000px;padding:0 16px}.f{height:640px;margin:0 0 32px}</style>
<h1>${text}</h1><div id="all"></div><script>${lib}</script>
<script>for(const f of ${json}){const d=document.createElement("div");d.className="f";document.getElementById("all").append(d);Plotly.newPlot(d,f.data,f.layout,{responsive:true,displaylogo:false})}</script></html>`;
}

export async function render(f: Figure, format: Format, s: Style): Promise<Uint8Array> {
  switch (format) {
    case "csv": return strToU8(csv(f.table.header, f.table.rows));
    case "html": return strToU8(await interactive([f], f.title));
    case "svg": return strToU8(svgText(await image(f, s, "svg")));
    case "pdf": return api.figure("pdf", svgText(await image(f, s, "svg")), s.dpi);
    default: return api.figure(format, bytes(await image(f, s, "png")) as BodyInit, s.dpi);
  }
}

export async function exportFigure(f: Figure, format: Format, s: Style) {
  await download(`${f.id}.${format === "tiff" ? "tif" : format}`, await render(f, format, s));
}

export async function exportAll(o: {
  name: string; figures: Figure[]; formats: Format[]; style: Style; files: Record<string, Uint8Array | string>;
  progress: (done: number, total: number) => void; cancelled: () => boolean;
}): Promise<string | null> {
  const out: AsyncZippable = {}, perFigure = o.formats.filter((f) => f !== "html");
  const total = o.figures.length * perFigure.length;
  let done = 0;
  for (const [i, f] of o.figures.entries()) {
    const stem = `${String(i + 1).padStart(2, "0")}-${f.id}`;
    for (const format of perFigure) {
      if (o.cancelled()) return null;
      const ext = format === "tiff" ? "tif" : format;
      out[`${format === "csv" ? "figure-data" : `figures-${format}`}/${stem}.${ext}`] = [await render(f, format, o.style), { level: ["png", "tiff", "pdf"].includes(format) ? 0 : 6 }];
      o.progress(++done, total);
    }
  }
  if (o.formats.includes("html")) out["interactive-figures.html"] = strToU8(await interactive(o.figures, o.name));
  for (const [name, body] of Object.entries(o.files)) out[name] = typeof body === "string" ? strToU8(body) : body;
  const data = await new Promise<Uint8Array>((ok, bad) => zip(out, (e, d) => (e ? bad(e) : ok(d))));
  if (o.cancelled()) return null;
  return download(`${o.name.replace(/[^\w-]+/g, "-").replace(/^-|-$/g, "") || "study"}.zip`, data, "application/zip");
}
