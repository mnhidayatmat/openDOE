# openDOE

A web app for parametric optimisation of simulations. It plans the cases, fits a response surface to your results and proposes the best design for your goals. It runs on your own computer.

1. **Variables**: enter a minimum and maximum for each variable (2 to 6). The centre is calculated.
2. **Cases**: a central composite design (CCD) table. Export it to Excel or CSV, run the simulations, then type, paste or import the results.
3. **Model**: quadratic equation, ANOVA, R², adjusted and predicted R², and the error on check cases.
4. **Plots**: 2D contour, 3D surface, main effects, interaction, Pareto, predicted against simulated, residuals and normal plot.
5. **Optimise**: maximise, minimise or hit a target, with limits. Simulate the proposed design and compare it with the prediction.
6. **Export**: PNG, TIFF, SVG, PDF, interactive HTML and CSV for any plot, or everything in one ZIP.

The ventilation study is made-up sample data.

## Run

Needs Rust and Node.js 24 or newer.

```sh
cd web && npm ci && npm run build && cd ..
cargo build --release
./target/release/opendoe
```

Open http://localhost:4870. Build `web` first, because the program includes the built pages.

| Setting | Default |
| --- | --- |
| `OPENDOE_PORT` | `4870` |
| `OPENDOE_DB` | `openDOE/studies.db` in your user data folder |

The program accepts connections from this computer only and has no sign-in. Do not put it on a public server as it is.

## Test

```sh
cargo test --workspace
cd web && npm test
```

## Layout

- `crates/core`: designs, regression, ANOVA and optimiser
- `crates/server`: local web server, storage, Excel files and figure conversion
- `web`: React interface and Plotly figures

## Not included yet

- Running OpenFOAM or scFLOW cases automatically
- Kriging surrogate models and multi-objective search (NSGA-II)
