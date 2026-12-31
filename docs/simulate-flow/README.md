# Linking openDOE to scFLOW: the steps today and how to simplify them

A record of one full pass through openDOE, from a new study to scFLOW results. It was done in the desktop app on 31 December 2026 with Cradle CFD 2025.1 and a straight duct case. Each step notes what the user has to know or do. The second half suggests a simpler flow.

**Status (31 December 2026):** Ideas 1 to 6 below are now built, apart from the native folder dialog in Idea 3. The study name was already editable at the top of the page, so it stays as it is. The screenshots show the flow as it was before.

**Study:** two variables, Inlet speed (0.5–1.5 m/s) and Turbulence intensity (2–10 %). One result, Pressure drop (Pa). A two-level factorial with a centre case, so 5 simulations.

**Case:** `D:\Cradle\scFLOW2025\Work\opendoe_test\case`, holding `duct.sph` and `duct.gph`. It is a 1 m × 0.1 m × 0.1 m duct with an inlet at x = 0 and an outlet at 0 Pa at x = 1, about 147k cells and 100 cycles.

---

## Part 1. The steps as they are today

### Step 1. Variables

![Empty variables step](img/02-variables-empty.png)

The user types each variable's name, unit, minimum and maximum, then the result's name and unit.

![Variables filled in](img/03-variables-filled.png)

**Friction:** low. The placeholder names, such as "Opening width", look like values already filled in. The study stays "Untitled study" because nothing asks for a name.

### Step 2. How the cases are arranged

![Design method](img/04-design.png)

The user picked a two-level factorial and set check cases to 0, which gives 5 simulations. The plot shows where the cases sit.

**Friction:** low. The check-cases box displayed "00" after typing.

### Step 3. Cases

![Case table](img/05-cases.png)

The case table, with an empty column for the results.

### Step 4. Simulate → Case

![Choose solver](img/06-solver.png)
![scFLOW selected](img/07-scflow-selected.png)

The user picks scFLOW. openDOE shows where it found it and asks whether to run here or on another computer. Then it asks for **"Your prepared case"**, as a full path typed in or chosen with Browse.

![Commands filled in](img/08-commands.png)

After the folder is chosen, a **Commands** section appears:

- **Run the simulation:** `JobLauncher_Bx64.exe -integrated_hpc "duct.sph" 1`
- **Commands after the run:** `openflow-post "{{latest:duct_*.fph}}" > report.txt`

**Friction:**
- "Prepared case" is jargon. The page doesn't say which files must be in the folder. Without the `.gph` mesh the run fails later, and nothing warns about it here.
- Two raw command boxes are shown to every user, including the `{{latest:…}}` template syntax.
- **The default command after the run gives no usable number.** The plain report lists field statistics, not a value on a boundary. To get a pressure drop the user had to know the `openflow-post` option and type `--average inlet PRES` by hand. This was the hardest step of the whole flow.

### Step 5. Simulate → Variables ("Click a number to link it")

![Link screen](img/09-link-start.png)

The whole `duct.sph` file is shown, with every number clickable. The user has to:

1. Know that the inlet speed is the `VELN` line inside the `BC_FLOWIO › inflow` block.
2. Scroll a 160-line file to line 81. In the app the inner list and the outer page scroll separately, which is awkward.
3. Click `1`, then click `5` on `TINT` (line 82) for the turbulence intensity.

![Scrolled to the inlet block](img/10-link-scrolled.png)
![Both variables linked](img/11-linked.png)

**Friction:**
- It needs knowledge of the scFLOW file format: `VELN`, `TINT`, `EVSR`, `BC_FLOWIO`.
- **It's easy to link the wrong number.** `TINT 5` appears for both the inlet (line 82) and the outlet (line 90), with nothing nearby to tell them apart. The link list shows "duct.sph 82 5", a line number with no meaning attached.
- Each variable gets a code name such as `Inlet_speed`, and formula syntax is explained before the user needs it.
- The link isn't checked against the unit. Nothing says that `TINT` is in % and matches a variable in %.

### Step 6. Simulate → Run (first case)

![Run tab](img/12-run-tab.png)
![Case 5 running](img/13-case5-running.png)
![Case 5 finished, results not chosen yet](img/14-case5-finished.png)

openDOE suggests running the centre case first, which is good. It finished in 2 min 12 s. Then a note appears: *"openDOE doesn't know yet where to read Pressure drop. Choose the results."*

**Friction:** the result can only be chosen after a full run, so the user goes Run → Results → Run. Nothing showed the time per case or an estimate for the rest.

### Step 7. Simulate → Results

![Results, nothing chosen](img/15-results-empty.png)

The user chooses a file (`report.txt`) and a way to read it ("a number in text" or "a column of a table"), and can add an optional "Convert" formula.

![Report preview](img/16-results-preview.png)

They click the number in the report preview.

![Brief error after the click](img/17-results-flicker.png)

For a moment it shows the error "the text before the number is empty", which goes away once the study saves.

![Result chosen](img/18-results-linked.png)

**Friction:**
- "A number in text", "a column of a table" and "Convert" describe how the file is parsed, not what the user wants to measure.
- "Commands after the run" shows up again here, with an example command the user has to adapt.
- The brief error looks like a failure.

### Step 8. Run the rest

![Result shown for case 5](img/19-run-with-result.png)
![The other 4 cases running](img/20-running-rest.png)

"Run the other 4 cases" starts the others. Each shows Running, then Finished with its pressure drop.

Results, each case about 2 min 10 s on 1 process:

| Case | Inlet speed (m/s) | Turbulence intensity (%) | In the case file | Pressure drop (Pa) |
|---|---|---|---|---|
| 1 | 0.5 | 2 | `VELN 0.5`, `TINT 2` | 0.1214 |
| 2 | 1.5 | 2 | `VELN 1.5`, `TINT 2` | 0.6553 |
| 3 | 0.5 | 10 | `VELN 0.5`, `TINT 10` | 0.1251 |
| 4 | 1.5 | 10 | `VELN 1.5`, `TINT 10` | 0.6936 |
| 5 | 1 | 6 | `VELN 1`, `TINT 6` | 0.3550 |

Speed drives the pressure drop. Turbulence intensity adds 3–6 %. The outlet's `TINT` stayed at 5 in every case, as intended.

### What the user needed to know

| Step | Knowledge needed |
|---|---|
| Case | Which files scFLOW needs (.sph + .gph), the folder path |
| Commands | The JobLauncher command line, the `{{latest:…}}` syntax |
| Results | The `openflow-post` options (`--average REGION FIELD`), the region names, the field code (`PRES`) |
| Linking | The `.sph` keywords (`VELN`, `TINT`), which block is the inlet, the line numbers |

Everything in this table is something openDOE can work out from the case files.

---

## Part 2. Ways to simplify it

### Idea 1. Read the case and show its settings in plain words (biggest gain)

The `.sph` file is structured. `BC_FLOWIO` holds named conditions, each with a type, its values and the region it applies to. `PROPERTY` holds materials, `TM_CYCLE` the cycles, and `INIT` the starting values. openDOE can parse these and show a table of settings instead of the raw file:

```
Settings in duct.sph                                     Changed by
────────────────────────────────────────────────────────────────────
Inlet "inflow" (region: inlet)
   Speed into the face            1 m/s                 [ Inlet speed        ▾ ]
   Turbulence intensity           5 %                   [ Turbulence intens. ▾ ]
   Eddy viscosity ratio           100                   [ keep               ▾ ]
Outlet "outflow" (region: outlet)
   Static pressure                0 Pa                  [ keep               ▾ ]
   Turbulence intensity           5 %                   [ keep               ▾ ]
Run
   Cycles                         100                   [ keep               ▾ ]
                                             Show the file instead ›
```

- Each row is tied to the same line and position as today, so the backend `Mark` doesn't change.
- Suggest a link when the units match (a m/s variable next to the m/s field) and the name is close.
- The "inlet" and "outlet" headings remove the TINT mix-up.
- Keep the raw file view as a fallback for keywords that aren't recognised, and for OpenFOAM.

**Where:** add `settings: Vec<Setting { group, label, unit, value, line, index }>` to `Inspection` in `crates/server/src/link.rs`, with a small table of known `.sph` keywords (VELN, VEL, TINT, EVSR, PRES, TEMP, MASS/VOLU flow, TM_CYCLE, …). The Variables tab in `web/src/steps/Simulate.tsx` then shows a table of settings.

### Idea 2. Choose results by what to measure, not by file and command (removes the hardest step)

The region names are already in the `.sph` file, under each `BC_FLOWIO` block and on the faces. So openDOE can offer a measurement form **before any run**:

```
Pressure drop (Pa)     [ Average ▾ ] of [ Pressure ▾ ] on [ inlet ▾ ]
                         Average | Flow rate | Force | Bulk average | Value at a point
```

openDOE writes the `openflow-post` command itself, for example `--average inlet PRES`, `--flow-rate outlet` or `--force wall`. These map one-to-one onto options `openflow-post` already has. One `report.txt` with one known line per result means the reader can be fixed in code, so "a number in text", the column choice and the `find` text all disappear.

- The user no longer has to wait for a run to finish before choosing results.
- "Commands after the run" moves under **Advanced** for custom post-processing.
- A difference such as inlet minus outlet can be a formula in "Convert", relabelled as "Formula (optional)".

**Where:** add `Output.measure: Option<Measure { kind, field, region }>`. When it's set, `inspect` and `prepare` build the `after` command from the measures. The current text and table reading stays for custom outputs.

### Idea 3. A checked case folder instead of "prepared case"

```
Base case — a case that already runs in scFLOW
D:\Cradle\scFLOW2025\Work\opendoe_test\case          [ Choose folder… ]
   ✓ duct.sph   case settings
   ✓ duct.gph   mesh, 147,521 cells
   ✓ scFLOW 2025.1 found
   ✗ (example) duct.gph missing — save the mesh in scFLOWpre first
```

- Use the native folder dialog. The desktop app already includes `rfd`.
- Check for the `.gph` named by the `GPH` line, plus the solver version. Show the cell count when it's cheap to read, and run time estimates can be based on it.
- Rename it **"Base case"**, with a one-line description.

### Idea 4. Hide the commands by default

Put **Run the simulation** and **Commands after the run** under an "Advanced: custom commands" disclosure, closed by default. Show only a one-line summary: *"openDOE runs scFLOW with 1 process and reads the results with openflow-post."* Open it automatically only when the user needs a custom step, such as a scFLOWpre macro for a geometry change.

### Idea 5. Fewer tabs, in a guided order

Today there are four tabs (Case · Variables · Run · Results), and the user goes back and forth between Run and Results. With Ideas 1 and 2 everything can be set before a run:

1. **Base case.** Choose the folder; it's checked.
2. **What changes.** The settings table from Idea 1.
3. **What to measure.** The form from Idea 2.
4. **Run.** "Test one case" runs case 5 and shows its result next to the case settings, then asks *"Looks right? Run the other 4 (about 9 min)"*. The estimate comes from the first case's time.

At the top of the step, one summary sentence: *"openDOE will copy duct, set the inlet speed and turbulence intensity for each of 5 cases, run scFLOW and read the average pressure on the inlet."*

### Idea 6. Small fixes

- Remove the brief "the text before the number is empty" error in the result picker. Only check the output after the click has been saved.
- Ask for the study name in step 1, or take it from the case folder name.
- Make the link list's columns readable: "Inlet › Turbulence intensity" instead of "duct.sph 82 5".
- Show the code name (`Inlet_speed`) and the formula help only when the user opens a formula field.
- Stop the list scroll and the page scroll fighting in the Variables tab. Give the listing a fixed height and let the page scroll only outside it.
- The check-cases box showed "00".

### Suggested order of work

| Order | Change | Effort | Effect |
|---|---|---|---|
| 1 | Idea 2: results by measurement (plus the default command fix) | Medium | Removes the hardest step, no run needed first |
| 2 | Idea 1: table of settings for `.sph` files | Medium | Linking with no file-format knowledge, no TINT mix-up |
| 3 | Idea 4: commands under Advanced | Small | Less to read on the first screen |
| 4 | Idea 3: checked base case | Small | Catches a missing mesh before any run |
| 5 | Idea 5: guided order with test run and time estimate | Medium | One path from start to finish |
| 6 | Idea 6: small fixes | Small | Polish |

Ideas 1 and 2 are solver-specific parsers behind the existing `Link` and `Output` types, so OpenFOAM keeps working as it does now. It can get the same treatment later, for example a settings table from `0/U` boundary entries and measurements from `postProcessing` function objects.

## Part 3. From screening to a response surface

The 5 cases above are a two-level factorial with a centre case. Their straight-line equation fitted its own cases (R² 0.9950) but predicted badly (predicted R² 0.5915), because pressure drop rises with the square of the speed.

In **Variables**, the method was changed to a face-centred central composite design (CCD) with 2 check cases. openDOE kept the 5 finished results as cases 1 to 5, because the new table repeats them, and added 6 cases. **Run the other 6 cases (about 13 min)** ran only those.

| Case | Type | Inlet speed (m/s) | Turbulence intensity (%) | Pressure drop (Pa) |
|---|---|---|---|---|
| 1 | Corner | 0.5 | 2 | 0.1214 |
| 2 | Corner | 1.5 | 2 | 0.6553 |
| 3 | Corner | 0.5 | 10 | 0.1251 |
| 4 | Corner | 1.5 | 10 | 0.6936 |
| 5 | Centre | 1 | 6 | 0.3550 |
| 6 | Axial | 0.5 | 6 | 0.1230 |
| 7 | Axial | 1.5 | 6 | 0.6743 |
| 8 | Axial | 1 | 2 | 0.3469 |
| 9 | Axial | 1 | 10 | 0.3640 |
| 10 | Check | 1.1 | 7.78 | 0.4172 |
| 11 | Check | 0.9 | 4.22 | 0.2979 |

| | 5 cases, 4 terms | 9 cases + 2 checks, full quadratic |
|---|---|---|
| R² | 0.9950 | 1.0000 |
| Adjusted R² | 0.9799 | 1.0000 |
| Predicted R² | 0.5915 (weak fit) | 0.9999 (good fit) |
| Check error | – | 0.00019 Pa |

In coded units the equation is: pressure drop = 0.3551 + 0.2756·A + 0.0099·B + 0.0086·A·B + 0.0435·A² + 0.0003·B², where A is the inlet speed and B the turbulence intensity. The speed and its square decide the result; turbulence intensity adds about 0.01 Pa across its range, and its square doesn't matter (p = 0.78).

[`../model-guide.html`](../model-guide.html) explains how these numbers are worked out, for readers new to response surfaces.
