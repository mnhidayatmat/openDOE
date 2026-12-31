import type { DesignSpec, Factor, Inspection, Link, Optimum, Outcome, Output, Places, Preview, Project, Run, RunStatus, Solution, Term } from "./types.ts";
import type { Cell } from "./match.ts";
import { startTerms } from "./designs.ts";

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
  design: (factors: Factor[], design: DesignSpec) => ask<{ alpha: number; runs: (Omit<Run, "y"> & { coded: number[] })[] }>("design", { factors, design }),
  analyze: (p: Project) => ask<Outcome[]>("analyze", study(p)),
  simplify: (p: Project, response: number) => ask<Term[]>("simplify", { ...study(p), response, start: startTerms(p.design, p.factors.length) }),
  optimize: (p: Project) => ask<Optimum>("optimize", goals(p)),
  goalMap: (p: Project, points: number[][]) => ask<{ desirability: number; feasible: boolean }[]>("goal-map", { ...goals(p), points }),
  evaluate: (p: Project, x: number[]) => ask<Solution>("evaluate", { ...goals(p), x }),
  places: async (): Promise<Places> => (await call("solvers")).json(),
  setPlace: (key: string, value: string) => send("solvers", { key, value }, "PUT"),
  folders: async (path: string): Promise<{ path: string; parent: string | null; folders: { name: string; path: string }[] }> =>
    (await call(`folders?path=${encodeURIComponent(path)}`)).json(),
  inspect: (link: Pick<Link, "solver" | "template">) => ask<Inspection>("link/inspect", link),
  caseFile: (template: string, file: string) => ask<{ text: string; numbers: [number, number][] }[]>("link/file", { template, file }),
  runs: async (id: string): Promise<RunStatus> => (await call(`runs/${id}`)).json(),
  act: (id: string, action: "start" | "stop" | "collect", cases: number[] = []) => send(`runs/${id}/${action}`, { cases }),
  resultFiles: (id: string, run: number) => ask<string[]>(`runs/${id}/preview`, { case: run }),
  preview: (id: string, run: number, output: Output) => ask<Preview>(`runs/${id}/preview`, { case: run, output }),
  log: async (id: string, run: number) => (await call(`runs/${id}/log/${run}`)).text(),
  example: (name: string) => ask<{ id: string }>(`example/${name}`, {}),
  figure: async (format: "pdf" | "png" | "tiff", body: BodyInit, dpi: number) =>
    new Uint8Array(await (await call(`figure/${format}?dpi=${dpi}`, { method: "POST", body })).arrayBuffer()),
  sheetWrite: async (table: { title: string; header: string[]; rows: Cell[][]; input_from: number }) =>
    new Uint8Array(await (await send("sheet/write", table)).arrayBuffer()),
  saveFile: async (name: string, body: BodyInit): Promise<string | null> =>
    (await (await call(`window/save?name=${encodeURIComponent(name)}`, { method: "POST", body })).json()).path,
  sheetRead: async (file: File): Promise<Cell[][]> => (await call("sheet/read", { method: "POST", body: await file.arrayBuffer() })).json(),
};
