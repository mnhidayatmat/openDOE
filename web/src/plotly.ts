import plotlyUrl from "plotly.js-dist-min/plotly.min.js?url";

let loading: Promise<any> | undefined;

export function plotly(): Promise<any> {
  return (loading ??= new Promise((resolve, reject) => {
    const s = document.createElement("script");
    s.src = plotlyUrl;
    s.onload = () => resolve((window as any).Plotly);
    s.onerror = () => { loading = undefined; reject(new Error("The chart library could not be loaded.")); };
    document.head.append(s);
  }));
}
export const plotlySource = async () => (await fetch(plotlyUrl)).text();
