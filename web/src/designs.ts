import { quadraticTerms, type DesignSpec, type Method, type Term } from "./types.ts";

type Model = "quadratic" | "interactions" | "squares" | "linear";
export interface MethodInfo {
  id: Method; name: string; group: string; text: string; min: number; max: number; model: Model;
  centers?: boolean; half?: boolean; /** Suggested and largest number of cases, if you can choose it. */ cases?: (k: number) => [number, number];
}

const terms = (k: number) => 1 + 2 * k + (k * (k - 1)) / 2;
const response = "Response surface", space = "Flexible number of cases", screen = "Screening";

export const methods: MethodInfo[] = [
  { id: "ccd", name: "Central composite (CCD)", group: response, min: 2, max: 6, model: "quadratic", centers: true, half: true,
    text: "Corners, centre and one pair of points along each variable. The usual choice for optimisation." },
  { id: "boxbehnken", name: "Box–Behnken", group: response, min: 3, max: 6, model: "quadratic", centers: true,
    text: "Never sets all variables to their limits at once. Good when the extreme corners are impossible or hard to simulate." },
  { id: "doehlert", name: "Doehlert", group: response, min: 2, max: 6, model: "quadratic", centers: true,
    text: "Evenly spaced points in a round region. Needs few cases, but predicts less well in the corners." },
  { id: "threelevel", name: "Three-level full factorial", group: response, min: 2, max: 5, model: "quadratic", centers: true,
    text: "Every combination of minimum, centre and maximum. Thorough, but the case count grows very quickly." },
  { id: "doptimal", name: "D-optimal", group: space, min: 2, max: 6, model: "quadratic", cases: (k) => [Math.min(terms(k) + 5, 3 ** k), Math.min(200, 3 ** k)],
    text: "You set the number of cases, and openDOE picks the combinations that tell the equation the most." },
  { id: "latinhypercube", name: "Latin hypercube", group: space, min: 2, max: 6, model: "quadratic", cases: (k) => [2 * terms(k), 200],
    text: "Spreads the cases through the whole space, with a new value of every variable each time. Popular for computer simulations." },
  { id: "twolevel", name: "Two-level factorial", group: screen, min: 2, max: 6, model: "interactions", centers: true, half: true,
    text: "Every combination of minimum and maximum. Shows effects and interactions, but not curves." },
  { id: "plackettburman", name: "Plackett–Burman", group: screen, min: 5, max: 6, model: "linear", centers: true,
    text: "12 cases and the centre, to find which variables matter. Shows straight-line effects only, which interactions can distort." },
  { id: "taguchi", name: "Taguchi array (L9 or L27)", group: screen, min: 3, max: 6, model: "squares",
    text: "A balanced part of the three-level factorial. Shows the curve of each variable, but not interactions, which can distort the effects." },
];
export const groups = [response, space, screen];
export const methodOf = (d: DesignSpec) => methods.find((m) => m.id === (d.method ?? "ccd"))!;
export const available = (m: MethodInfo, k: number) => k >= m.min && k <= m.max;
export const range = (m: MethodInfo) => (m.max === m.min + 1 ? `${m.min} or ${m.max}` : `${m.min} to ${m.max}`);

/** The choices that matter for the method, with the suggested number of cases filled in. */
export function fullSpec(d: DesignSpec, k: number): DesignSpec {
  const m = methodOf(d);
  return {
    method: m.id, kind: m.id === "ccd" ? d.kind : "faced", half: Boolean(m.half && d.half && k >= 5),
    centers: m.centers ? d.centers : 1, checks: d.checks, cases: m.cases ? Math.max(0, Math.round(d.cases ?? m.cases(k)[0])) : null,
  };
}

/** Terms that the method can support; null means the full quadratic model. */
export function startTerms(d: DesignSpec, k: number): Term[] | null {
  const { model } = methodOf(d);
  if (model === "quadratic") return null;
  return quadraticTerms(k).filter((t) => {
    const single = t.filter(Boolean).length === 1, curved = t.includes(2);
    return model === "interactions" ? !curved : model === "squares" ? single : single && !curved;
  });
}
