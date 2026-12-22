import { api } from "./api.ts";
import { newGoal, type Project } from "./types.ts";

export const blankProject = (): Project => ({
  version: 1, name: "Untitled study", sample: false,
  factors: [{ name: "", unit: "", min: NaN, max: NaN }, { name: "", unit: "", min: NaN, max: NaN }],
  responses: [{ name: "", unit: "" }],
  design: { kind: "faced", half: false, centers: 1, checks: 3 },
  runs: [], terms: [null], goals: [newGoal()], fixed: [null, null],
});

/** Made-up formulas that behave roughly like a louvred opening. Not CFD results. */
const airflow = ([w, a, u]: number[]) => 0.72 * w * u * (1 - 0.5 * ((a - 12) / 60) ** 2) * (1 - 0.06 * w);
const draught = ([w, a, u]: number[]) => 0.3 * u * w ** 0.55 * (1 - 0.72 * (a / 60) ** 1.2);

export async function sampleProject(): Promise<Project> {
  const factors = [
    { name: "Opening width", unit: "m", min: 0.5, max: 2 },
    { name: "Louvre angle", unit: "°", min: 0, max: 60 },
    { name: "Wind speed", unit: "m/s", min: 1, max: 4 },
  ];
  const design = { kind: "faced" as const, half: false, centers: 1, checks: 4 };
  const { runs } = await api.design(factors, design);
  const round = (v: number) => Number(v.toPrecision(4));
  return {
    version: 1, name: "Sample: louvred opening", sample: true, factors, design,
    responses: [{ name: "Airflow", unit: "m³/s" }, { name: "Draught speed", unit: "m/s" }],
    runs: runs.map(({ kind, fit, x }) => ({ kind, fit, x, y: [round(airflow(x)), round(draught(x))] })),
    terms: [null, null],
    goals: [{ ...newGoal(), aim: "maximize" }, { ...newGoal(), limit_max: 0.8 }],
    fixed: [null, null, 2.5],
  };
}
