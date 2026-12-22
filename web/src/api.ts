import type { DesignSpec, Factor, Optimum, Outcome, Project, Run, Solution, Term } from "./types.ts";
import type { Cell } from "./match.ts";

async function call(path: string, init?: RequestInit): Promise<globalThis.Response> {
  let r: globalThis.Response;
  try {
    r = await fetch(`/api/${path}`, init);
  } catch {
    throw new Error("openDOE is not responding. Check that the program is still running.");
  }
  if (!r.ok) throw new Error((await r.json().catch(() => null))?.error ?? `The request failed (${r.status}).`);
  return r;
}
const send = (path: string, body: unknown, method = "POST") =>
  call(path, { method, headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
const ask = async <T>(path: string, body: unknown): Promise<T> => (await send(path, body)).json();

const study = (p: Project) => ({ factors: p.factors, runs: p.runs.map(({ x, y, fit }) => ({ x, y, fit })), terms: p.terms });
const goals = (p: Project) => ({ ...study(p), goals: p.goals, fixed: p.fixed });

export const api = {
  list: async (): Promise<{ id: string; name: string; updated: number }[]> => (await call("projects")).json(),
  create: (p: Project) => ask<{ id: string }>("projects", p),
  load: async (id: string): Promise<Project> => (await call(`projects/${id}`)).json(),
  save: (id: string, p: Project) => send(`projects/${id}`, p, "PUT"),
  remove: (id: string) => call(`projects/${id}`, { method: "DELETE" }),
  design: (factors: Factor[], design: DesignSpec) => ask<{ alpha: number; runs: Omit<Run, "y">[] }>("design", { factors, design }),
  analyze: (p: Project) => ask<Outcome[]>("analyze", study(p)),
  simplify: (p: Project, response: number) => ask<Term[]>("simplify", { ...study(p), response }),
  optimize: (p: Project) => ask<Optimum>("optimize", goals(p)),
  goalMap: (p: Project, points: number[][]) => ask<{ desirability: number; feasible: boolean }[]>("goal-map", { ...goals(p), points }),
  evaluate: (p: Project, x: number[]) => ask<Solution>("evaluate", { ...goals(p), x }),
  figure: async (format: "pdf" | "png" | "tiff", body: BodyInit, dpi: number) =>
    new Uint8Array(await (await call(`figure/${format}?dpi=${dpi}`, { method: "POST", body })).arrayBuffer()),
  sheetWrite: async (table: { title: string; header: string[]; rows: Cell[][]; input_from: number }) =>
    new Uint8Array(await (await send("sheet/write", table)).arrayBuffer()),
  sheetRead: async (file: File): Promise<Cell[][]> => (await call("sheet/read", { method: "POST", body: await file.arrayBuffer() })).json(),
};
