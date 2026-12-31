# openDOE

A desktop app for parametric optimisation of simulations, for macOS and Windows. It plans the cases, fits a response surface to your results and proposes the best design for your goals. It runs on your own computer.

1. **Variables**: enter a minimum and maximum for each variable (2 to 6). The centre is calculated.
2. **Cases**: a table from the method that you choose, with a picture of how its cases are arranged. The methods are central composite (CCD), Box–Behnken, Doehlert, three-level factorial, D-optimal, Latin hypercube, two-level factorial, Plackett–Burman and Taguchi. Changing the method or the limits keeps the results of cases that the new table repeats, such as the corners and centre when a two-level factorial becomes a central composite design. Export it to Excel or CSV, or type, paste and import results that you already have.
3. **Simulate**: link a prepared OpenFOAM, openFLOW or scFLOW case, run every case and read the results back.
4. **Model**: quadratic equation, ANOVA, R², adjusted and predicted R², and the error on check cases.
5. **Plots**: 2D contour, 3D surface, main effects, interaction, Pareto, predicted against simulated, residuals and normal plot.
6. **Optimise**: maximise, minimise or hit a target, with limits. Simulate the proposed design and compare it with the prediction.
7. **Export**: PNG, TIFF, SVG, PDF, interactive HTML and CSV for any plot, or everything in one ZIP.

The ventilation study is made-up sample data. The OpenFOAM and openFLOW examples on the start page run real simulations.

## Install

Get the installer from the Releases page of this repository, when a release is published. openDOE opens in its own window.

- **macOS 11 or newer**: open the `.dmg` and drag openDOE to Applications. The app isn't signed by an Apple developer account, so macOS blocks the first start: open **System Settings > Privacy & Security** and choose **Open Anyway**.
- **Windows (64-bit)**: run the `-windows-setup.exe` file. If SmartScreen shows a warning, choose **More info > Run anyway**. The window needs the Microsoft Edge WebView2 Runtime, which Windows 11 and updated Windows 10 already have.

Closing the window quits openDOE. It saves your last changes, and asks first if simulations are running. On macOS, messages go to `~/Library/Logs/openDOE.log`.

Removing openDOE keeps your studies and simulation folders.

## Run from source

Needs Rust and Node.js 24 or newer.

```sh
cd web && npm ci && npm run build && cd ..
cargo build --release
./target/release/opendoe-desktop
```

To use a browser instead, for example on Linux, start `./target/release/opendoe` and open http://localhost:4870. Build `web` first, because the program includes the built pages.

| Setting | Default |
| --- | --- |
| `OPENDOE_PORT` | `4870`. The desktop app takes another one if a different program uses it |
| `OPENDOE_DB` | `openDOE/studies.db` in your user data folder |
| `OPENDOE_RUNS` | `openDOE-runs` in your home folder. OpenFOAM needs a path without spaces |

The program accepts connections from this computer only and has no sign-in. Do not put it on a public server as it is: a study can hold commands, and openDOE runs them.

## Link a solver

1. **Case**: choose the solver and the base case, the folder of one case that already runs. openDOE only works on copies of it. It checks the folder, for example that the mesh is there, and fills in the run command. The commands stay hidden until you need an extra step.
2. **What changes**: for openFLOW and scFLOW, openDOE lists the settings of the `.sph` file in words, such as "inlet › Speed into the face: 1 m/s", and suggests one for each variable with the same unit. Choose a variable or a formula, such as `Angle * 2` or `Speed * cosd(30)`, for each setting you want to change. For anything else, click a number in the whole file, or write `{{Speed}}` or `{{Slot_opening / 2}}` in any text file of the case or in a command.
3. **What to measure**: for openFLOW and scFLOW, choose a measurement for each result, such as the average pressure on `inlet`, the flow rate through `outlet` or the force in x on a wall. This works before any case has run; openDOE runs `openflow-post` itself. A result can also come from a file: click its number in a finished case, and openDOE reads the same place in every case.
4. **Run**: run one case first. openDOE shows its results and how long the others will take, then runs the rest.

| Solver | Suggested run command | Results |
| --- | --- | --- |
| OpenFOAM | `Allrun`, or the mesh commands and the solver from `controlDict` | tables in `postProcessing`, or the log |
| openFLOW | `openflow-sol --case NAME.sph --no-vtk` | measured with `openflow-post`, or a file |
| scFLOW | `JobLauncher_Bx64.exe -integrated_hpc NAME.sph 1` | measured with `openflow-post` in the last `NAME_<cycle>.fph`, or a file |

`{{latest:NAME_*.fph}}` in a command after the run stands for the newest file that matches.

openFLOW ends with an error when a run doesn't converge, so openDOE marks that case as failed.

### scFLOW

scFLOW runs on Windows. Conditions in the `.sph` file, such as a speed or an angle, can be linked directly. The mesh is in the `.gph` file, so a variable that changes the geometry needs your own command before the solver that makes the mesh again, for example a scFLOWpre macro.

The case folder needs both the `.sph` and the `.gph` file. Saving the solver files in scFLOWpre writes only the `.sph`, so save the mesh as well (`SavePolyFile` in a macro).

Tested with Cradle CFD 2025.1 on Windows 11: a duct with the inlet speed and turbulence intensity linked from the settings list, and the average pressure on the inlet measured in each case.

### Run on another computer

1. Choose **Run on another computer** and prepare the cases.
2. Copy the folder that openDOE shows to the other computer.
3. Start `run-all.sh`, or `run-all.bat` on Windows. Load the OpenFOAM environment first, or put the openFLOW programs on the `PATH`. For scFLOW, set `CRADLE_BIN` to the `Programs_x64` folder if it isn't in the usual place.
4. Copy the folder back to the same place and choose **Read the results**.

Finished cases are skipped when you start the script again.

## Test

```sh
cargo test --workspace
cd web && npm test
```

## Make the installers

- macOS: build `web`, then run `packaging/macos/build.sh`. The `.dmg` is saved in `target/dist`.
- Both systems: start the **Installers** workflow on GitHub, or push a tag such as `v0.3.0` to get a draft release with both files.

## Layout

- `crates/core`: designs, regression, ANOVA and optimiser
- `crates/server`: local web server, solver runs, storage, Excel files and figure conversion
- `crates/desktop`: window, menus, save dialogs and quitting of the desktop app
- `web`: React interface and Plotly figures
- `packaging`: macOS app and Windows installer
- `examples`: OpenFOAM and openFLOW example cases, included in the program
- `docs`: how the scFLOW link was tested and simplified, and a beginner's guide to how the model and its R² values are worked out (`model-guide.html`, open it in a browser)

## Not included yet

- Ready-made geometry changes for scFLOW
- Job queues such as Slurm
- Kriging surrogate models and multi-objective search (NSGA-II)
