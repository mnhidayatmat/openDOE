import { label, type Factor, type Response, type Run } from "./types.ts";

export type Cell = string | number | null;
export interface Imported { runs: Run[]; filled: number; replaced: number; problems: string[] }

const clean = (v: Cell) => String(v ?? "").trim().toLowerCase().replace(/\s+/g, " ");
const names = (v: { name: string; unit: string }) => [clean(v.name), clean(v.unit.trim() ? `${v.name} (${v.unit})` : v.name)];

/** Puts results from a spreadsheet into the matching cases. A row whose variable values differ from the case is refused. */
export function matchResults(cells: Cell[][], factors: Factor[], responses: Response[], runs: Run[]): Imported {
  const head = cells.findIndex((r) => r.some((c) => clean(c) === "case"));
  if (head < 0) throw new Error("The file needs a header row with a column called Case. Export the case table first, then fill it in.");
  const header = cells[head].map(clean);
  const column = (v: { name: string; unit: string }) => header.findIndex((h) => h !== "" && names(v).includes(h));
  const caseCol = header.indexOf("case");
  const yCols = responses.map(column), xCols = factors.map(column);
  if (yCols.every((c) => c < 0)) throw new Error(`No result column found. Expected: ${responses.map(label).join(", ")}.`);

  const out = runs.map((r) => ({ ...r, y: [...r.y] }));
  const problems: string[] = [], seen = new Set<number>();
  let filled = 0, replaced = 0;
  responses.forEach((r, i) => { if (yCols[i] < 0) problems.push(`No column found for ${r.name}.`); });
  for (const row of cells.slice(head + 1)) {
    const id = row[caseCol];
    if (id == null || id === "") continue;
    const run = typeof id === "number" ? out[id - 1] : undefined;
    if (!run) { problems.push(`Case ${id} is not in this study.`); continue; }
    if (seen.has(id as number)) { problems.push(`Case ${id} appears twice; the first row was used.`); continue; }
    seen.add(id as number);
    const moved = factors.find((f, i) => {
      const v = xCols[i] < 0 ? null : row[xCols[i]];
      return v != null && !(typeof v === "number" && Math.abs(v - run.x[i]) <= (f.max - f.min) * 1e-4);
    });
    if (moved) { problems.push(`Case ${id} was skipped: ${moved.name} in the file differs from the case table.`); continue; }
    yCols.forEach((c, i) => {
      const v = c < 0 ? null : row[c] ?? null;
      if (v === null) return;
      if (typeof v !== "number") { problems.push(`Case ${id}: "${v}" is not a number.`); return; }
      if (run.y[i] === null) filled++;
      else if (run.y[i] !== v) replaced++;
      run.y[i] = v;
    });
  }
  return { runs: out, filled, replaced, problems };
}
