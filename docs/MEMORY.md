# Datum Flow: project memory

> **Paste this file at the start of each new session**, or just open the repo: `CLAUDE.md` tells Claude to read it.
> It records what exists, why, and what comes next. Update it at the end of every session.

| | |
| --- | --- |
| **Product** | Datum Flow: fluid-flow simulation (CFD) on the desktop. Draw or load a geometry, choose a fluid, set inlets, outlets and walls, mesh, solve, and see velocity, pressure and temperature, with pressure drop, flow rate, drag and lift, heat transfer. Every release proves its answers in a built-in verification report |
| **Tagline** | "Fluid flow simulation: draw it, set the flow, see and check the results." |
| **Current version** | 0.1.5 (2026-11-18) |
| **Repo** | `Edgar-Mendonca/Datum-Flow` · branch `claude/magical-galileo-k8g6qh` (the first branch pushed) |
| **Stack** | Rust engine (`crates/`, own solver), Tauri 2, SolidJS + strict TypeScript; CPU only (threads), no GPU in 0.x |
| **Identifier** | `com.edgarmendonca.datumflow` · files `.dflow` (JSON, `format` 1) · installer `DatumFlow-x.y.z-setup.exe` + `SHA256SUMS.txt` · publisher "Datum" |
| **Accent** | Cobalt `#2F45B5` (`--blue2` `#25389A`, `--sky` `#9AA8E6`, `--pale` `#ECEEFA`, `--sel` `#DEE3F7`, `--sel2` `#C3CAF0`; dark `#8C9CF0`; File sidebar `#1A2560`). Results colour maps are separate from the accent |
| **Logo** | `docs/brand/datum-flow-icon.svg` (final, from the hub's `brand/`): a venturi with three streamlines and the amber diamond in the throat |
| **Brief** | `Edgar-Mendonca/Datum` › `briefs/DATUM-FLOW.md` (hub session 46, 2026-11-12): every decision made up front |
| **Reference repos** | `Edgar-Mendonca/Datum` (FAMILY, MEMORY, brain), `Edgar-Mendonca/Datum-Mesh` (closest relative: T6 elements, spade mesher, faer, verification report), `Edgar-Mendonca/Datum-Plan` (the shell), `Edgar-Mendonca/Datum-Calc` (units), `Edgar-Mendonca/Datum-Plot` (chart style) |

## Purpose

To give engineers, researchers and students trustworthy fluid-flow simulation without a specialist setup: a free app that meshes, solves and shows the flow, and proves its own answers.

- **For:** mechanical, process, HVAC and energy engineers; researchers; students and lecturers.
- **Different because:** trust you can see (a verification report in every release; mass conservation and setup checks on every case), free and open (MIT), simple (draw, set, solve, read), honest about its limits (laminar only in 0.1, and it says so before solving).
- **In the family:** Datum Flow is the fluids app. Datum Mesh keeps solids and heat conduction. They meet later: flow loads into Mesh, and conjugate heat transfer.

## 1. Architecture

The engine is six pure-Rust crates; the shell and the window only show what they compute.

```
flow-core ─▶ flow-mesh ─▶ flow-solve ─▶ flow-post ─▶ flow-verify
 (model)      (mesh,        (assembly,    (fields,     (cases, report)
              checks)       Newton)       integrals)        │
     └────────────┴─────────────┴────────────┴──────────────┴─▶ src-tauri (commands) ─▶ ui (window)
                                                              └─▶ flow-cli
```

- **Method:** Taylor–Hood finite elements on six-node triangles (velocity and temperature on six nodes, pressure on three corners; curved sides on arcs). One coupled system for velocity, pressure and temperature. Momentum in the Laplace form (−μ∇²u), so a pressure outlet is the natural "do nothing" condition and fully developed flow leaves undisturbed. Boussinesq buoyancy.
- **In time (0.2.0):** `time::march`: each step is the same Newton level with `Setup::inertia` (∂x/∂t = a0 x + hist, consistent mass); BDF1 first, then variable-step BDF2; predictor = polynomial through the last three states; error = Milne factor × (corrector − predictor), RMS over free nodes, over the largest speed (and temperature difference); reject above the accuracy; next step × 0.9 (acc/err)^(1/3) in [0.2, 2]. The scale of "converged" is frozen at the cold start's.
- **Nonlinear solve:** `picard` Picard iterations, then Newton with a backtracking line search on scaled residuals; on failure, continuation: boundary speeds, outlet pressures and gravity are scaled from 10% up to 100% in adaptive steps, each from the last answer.
- **Convergence:** each block of the residual (momentum, continuity, energy) is scaled by its largest value so far, starting from the fluid at rest; continuity is never scaled by less than (largest speed) × (lumped areas)/L, so a flow starting from rest is not judged against round-off.
- **Linear solve:** sparse LU with partial pivoting (faer) behind the `LinearSolver` trait; the pattern is built once from node adjacency and the symbolic analysis reused. From 0.2.9 `iterative::Auto` chooses: direct up to 300 000 unknowns, else flexible GMRES(100) with a block upper-triangular preconditioner (smoothed-aggregation multigrid with ILU(0) smoothing for the velocity and temperature blocks, pressure convection–diffusion for the Schur complement, its A_p factorised directly); fallback to direct up to 600 000 unknowns. From 0.2.10 Auto also needs the direct solver's estimated memory to fit (else iterative), the fallback likewise; the velocity and temperature blocks are put in reverse Cuthill–McKee order and smoothed by block-Jacobi ILU(0); GMRES keeps no preconditioned basis.
- **Threads (0.2.10):** `par::Plan` shares the assembly over the threads by owners (Morton-ordered parts; each adds only to the entries it owns, in the serial order), with an element-to-entry map; the products, dot products and ILU parts of the iterative solver run on every core. Every result is the same to the last bit on any number of threads (the direct factorisation: to round-off). `SolverSettings::threads` (0 = every core) sets the pool of a solve or march.
- **Forces and wall heat flows:** the residual at fixed unknowns is the reaction (traction, heat flux) on that node. Summed over a boundary's nodes it gives the force or heat flow to far better accuracy than differentiated fields. Corner nodes shared with another boundary are integrated directly instead, from the element's gradients.
- **Streamlines:** level lines of the stream function ψ, found by a finite-element solve (the function whose gradient best fits (−v, u)).
- **Units:** SI in the engine and the file; `flow_core::units` converts for display.

### Files

| File | What it does |
| --- | --- |
| `crates/flow-core/src/model.rs` | The model: shapes (polygons with arc sides, circles), fluid, physics, boundaries, mesh and solver settings, monitors, probes, lines, view; `normalize` makes any loaded model safe |
| `crates/flow-core/src/doc.rs` | `Doc` and `Op`: every edit, applied to a copy and kept only if sound; undo and redo |
| `crates/flow-core/src/file.rs` | The `.dflow` file: versioned JSON, forgiving reader with notes, migrations |
| `crates/flow-core/src/fluid.rs` | Water, air and a light oil at a temperature, each with its source |
| `crates/flow-core/src/units.rs` | Display units (SI, US) by kind of quantity; number formatting |
| `crates/flow-core/src/numbers.rs` | Reynolds, Rayleigh and Prandtl numbers; the turbulence limits |
| `crates/flow-core/src/examples.rs` | The examples and templates as complete models |
| `crates/flow-core/src/wire.rs` | What the window is sent after every action |
| `crates/flow-core/src/hardening.rs` | Hardening tests: failed edits, random and hostile edits, damaged files, speed |
| `crates/flow-cli/src/engine.rs` | The session the window and the command line share: mesh, check, solve (as a job for a worker thread), fields, values, exports |
| `crates/flow-mesh/src/mesh.rs` | The mesher: graded edge points, constrained Delaunay with refinement (spade), fluid triangles, boundary tagging, midside nodes on arcs, quality report |
| `crates/flow-mesh/src/size.rs` | The size field: finer at walls, sharp corners, wakes and asked-for places, growing away from them |
| `crates/flow-mesh/src/layers.rs` | Boundary layers: offsets along walls, their triangles, the inner outline, fold and crossing checks |
| `crates/flow-cli/src/adapt.rs` | Adaptive refinement: the mesh–solve–estimate–refine loop |
| `crates/flow-post/src/paths.rs` | The flow across a line (exact piecewise Gauss between element sides) and particle paths (RK4, closed-loop and wall detection) |
| `crates/flow-mesh/src/check.rs` | The checks before solving (the boundary wizard) |
| `crates/flow-mesh/src/three/` (0.2.11) | 3D meshing: `mesh3.rs` (the `Mesh3` type: corners first, boundary faces tagged, closure and topology checks, the inner-vertex split), `elem.rs` (27-node bricks and 10-node tetrahedra: shape functions, rules, faces), `hex/` (the mapped and swept brick mesher from Datum Mesh, made 27-node), `tets.rs` (the drawing's triangles swept into prisms cut into tetrahedra), `build.rs` (a model's 3D shape: region to the mesher's solid, the strip cut round a hole, Automatic), `quality.rs` (the quality report), `msh.rs` (.msh and .inp read, .msh written), `gmsh.rs` (Gmsh found, scripted, run, its faces tagged by place), `tests.rs` |
| `crates/flow-cli/src/three.rs` (0.2.11) | The session's 3D mesh: made (own mesher or Gmsh) or imported, its view for the window (surface triangles with tags, quality and edge marks), names of tags, the .msh export |
| `crates/flow-verify/src/meshing3.rs` (0.2.11) | The 3D meshing rows: volumes (extruded exact, revolved order 4), Jacobians, closed boundary and the divergence theorem, node counts, inner vertices, the .msh round trip |
| `ui/src/view3d.tsx` (0.2.11) | Extrude, Revolve and 2D Only; 3D Mesh, Import Mesh, Export .msh; the 3D view (painter's algorithm on a 2D canvas, orbit, pan, zoom, colour by boundary or quality, edges); the 3D quality panel; the 3D shape's properties |
| `crates/flow-solve/src/fe.rs` | Shape functions, quadrature, element geometry |
| `crates/flow-solve/src/setup.rs` | The discrete problem: fixed unknowns and boundary loads from a model, or by hand for verification |
| `crates/flow-solve/src/assemble.rs` | Residual and Jacobian (Picard or Newton); the equations are written at the top |
| `crates/flow-solve/src/sparse.rs` | Sparse matrix, `LinearSolver` (with `structure`, `pressure`, `report` since 0.2.9), `Blocks`, `PressureOps`, `LinearReport`, the faer LU |
| `crates/flow-solve/src/krylov.rs` | Row-compressed blocks (`Csr`), ILU(0), flexible GMRES(m) |
| `crates/flow-solve/src/amg.rs` | Smoothed-aggregation multigrid (ILU(0) smoothing, two V-cycles), sparse products and transposes |
| `crates/flow-solve/src/iterative.rs` | The block preconditioner (PCD, or LSC without pressure operators), `Iterative`, `Auto` (the model's Linear setting) |
| `crates/flow-solve/src/par.rs` | Work on every core (0.2.10): the assembly plan (owners, element-to-entry map), `with_threads`, deterministic dot products and row-wise products |
| `crates/flow-solve/examples/assembly.rs` | Exploration: serial and parallel assembly on 1, 2, 4 threads, times and bit-for-bit agreement |
| `crates/flow-cli/examples/big.rs` | Exploration: a model of about a million unknowns through the engine: mesh, solve, values, fields, file size and times |
| `crates/flow-verify/src/parallel.rs` | Verification of the work on several threads: assembly bit for bit, solves on 1 and 4 threads, 2D-1 at about a million unknowns, the 1/2/4-thread table |
| `crates/flow-solve/examples/gmres.rs` | Exploration: the cavity or the cylinder solved direct and iterative, on any number of threads; time, memory, iterations |
| `crates/flow-verify/src/linear.rs`, `examples/linear_rows.rs` | Verification of the iterative solver: same answers as direct, iterations against mesh size; a printer for those rows |
| `crates/flow-solve/src/solve.rs` | Picard, Newton with line search, continuation, residual history, stop |
| `crates/flow-solve/src/time.rs` | Time-dependent flow: variable-step BDF2 marching, the predictor and Milne error estimate, step control, the ramp |
| `crates/flow-verify/src/transient.rs` | The time-dependent verification cases: Couette and channel flow started from rest, the decaying Taylor–Green vortex, vortex shedding (2D-2) |
| `crates/flow-verify/src/stabilised.rs` | SUPG checks: heat carried at Péclet 1000 (exact), the units guard, Poiseuille and Kovasznay with stabilisation |
| `crates/flow-verify/src/solids.rs` | Solid-part checks: the composite wall (exact), Kaminski & Prakash (1986), Quintero & Vera (2017), straight fins (exact 1D) |
| `crates/flow-post/src/series.rs` | Time series: whether a monitor oscillates, its period (upward crossings of the middle value), and its extremes (parabolic peaks) and mean over the last full period |
| `crates/flow-cli/examples/shed.rs` | Exploration of the Re 100 cylinder: coefficients against time and the oscillation measured, for any mesh and step |
| `crates/flow-solve/src/advice.rs` | Plain advice when a solve does not converge |
| `crates/flow-post/src/fields.rs` | Nodal fields: speed, pressure, temperature, vorticity, stream function |
| `crates/flow-post/src/locate.rs` | Finding the element that holds a point |
| `crates/flow-post/src/values.rs` | Probes, line plots, arrows; flow rate, pressure drop, forces, heat flow, Nusselt number, mass and heat balance |
| `crates/flow-post/src/export.rs` | VTU and CSV |
| `crates/flow-core/src/pack.rs` | Exact, compact storage of long arrays in the file (base64), and the fingerprint that ties stored results to their model |
| `crates/flow-core/src/dxf.rs` | Outlines from a DXF drawing: lines, arcs, circles, polylines |
| `crates/flow-sketch/src/lib.rs` | The sketcher's engine: `Session` (commands, undo, solve), `view` for the window, `outline` (regions as shapes, edges named by curve), `seed` (shapes drawn as a sketch), `follow` (boundaries by edge name), `SketchMode` (open, finish) |
| `crates/flow-verify/src/cases.rs` | The verification cases: exact solutions, manufactured solution, Kovasznay, cylinder, cavity, heated cavity, step |
| `crates/flow-verify/src/gci.rs` | The Grid Convergence Index (Celik et al. 2008) |
| `crates/flow-verify/src/report.rs`, `report.json`, `src/bin/report.rs` | The record's shape, the record shipped with the app, and the program that runs every case and writes it with `docs/VERIFICATION.md` and `docs/verification/<version>.{md,json}` |
| `crates/flow-verify/src/tests.rs` | The cases as tests; the full suite is `#[ignore]` (nightly and release) |
| `crates/flow-cli/src/cli.rs`, `main.rs` | `flow-cli`: solve, check, mesh, example, verify from the command line |
| `crates/flow-cli/examples/bridge.rs` | The UI tests' fixture and line-protocol bridge to the real engine |
| `src-tauri/src/main.rs` | The shell: commands, `guard()`, atomic saves, recovery, options |
| `src-tauri/src/update.rs`, `pdf.rs` | The updater (`REPO = "Edgar-Mendonca/Datum-Flow"`); writing PDFs |
| `ui/src/store.ts`, `api.ts`, `cmds.ts` | State, the commands and their types, the command table (and the stubs not yet wired) |
| `ui/src/ribbon.tsx`, `backstage.tsx`, `ui.tsx`, `help.tsx`, `roadmap.tsx`, `print.tsx` | The family window: ribbon, File page, dialogs, help cards, roadmap, printing |
| `ui/src/canvas.tsx` | The 2D view: shapes, grid, edges by boundary, drawing tools, pan and zoom, layers for mesh and results |
| `ui/src/side.tsx` | The sidebar of views, the step-by-step Setup panel, and the Values, Plots, Checks and Verify pages |
| `ui/src/tree.tsx`, `inspector.tsx`, `bottom.tsx` | Model tree (Model and Results tabs), inspector, bottom panel (Residuals, Monitors, Checks, Tables, Messages) |
| `ui/src/status.tsx`, `tables.tsx`, `hint.tsx` | Status badges and the results tree; the Tables tab; hint cards |
| `crates/flow-core/src/params.rs`, `crates/flow-cli/src/sweep.rs`, `ui/src/params.tsx` | Parameters, uses and expressions; the sweep runner and edits with sketch dimensions; the Parameters table and the Sweep page |
| `ui/src/sketch.tsx` | The sketcher's window side: tools, constraint buttons, dimensions drawn and typed in place, finish and cancel |
| `tests_ui/run.cjs`, `harness.cjs`, `realapp.sh` | Playwright checks of the window against the real engine (the harness: local server, mocked shell, engine bridge; shared with the guide's screenshots); screenshots of the real app |
| `ui/src/tour.tsx` | The tutorial notes: a card per view with Back and Next, Help › Tutorial and Tutorial Notes |
| `docs/guide/en.md`, `docs/guide/img/`, `docs/guide/pdf/` | The guide's text, its screenshots and the PDF the release attaches |
| `tests_ui/guide_shots.cjs`, `scripts/guide.cjs` | The guide's screenshots (the tutorial solved by the real engine, numbered markers) and the PDF builder (`npm run guide`) |
| `docs/REFERENCES.md` | The reference values on file, with the equation or table each comes from, and the papers still missing |
| `tools/commercial-names.txt` | Product names that must not appear in public words |
| `.github/workflows/ci.yml`, `nightly.yml`, `release.yml` | Fast checks on push; heavy checks nightly; the release with build provenance |

### Release flow

Bump the version in the root `Cargo.toml`, add the CHANGELOG section, regenerate the verification report, run every check, push, then run `release.yml` by hand. It runs the full verification suite in release mode, builds the installer, writes `SHA256SUMS.txt`, attests provenance, tags and publishes.

### How we work

1. The user reviews a release and sends screenshots.
2. Reproduce first.
3. Big asks get a plan file and questions; build after the answers.
4. Engine first (with a test), then the UI.
5. Check every change in the real app (Xvfb screenshots, `tests_ui/realapp.sh`).
6. Add a UI test for every bug.
7. Run all checks: clippy `-D warnings`, `cargo test` (with the hardening tests and verification cases), the UI type-check and UI tests, `cargo deny check`.
8. Release.
9. Report in plain language: what changed, what was checked, what is not done.

## 2. Decisions

| Version | Decision | Why |
| --- | --- | --- |
| 0.1.0 | **Datum Flow is the family's fluids app**; Datum Mesh keeps solids and conduction; the old "pipe pressure drop" idea of this name is retired to Calc and Schema | The brief (hub session 46) |
| 0.1.0 | **Own solver in Rust inside the app**; GPL solvers only ever as separate optional programs (0.6) | No mature CFD code can be built into an MIT app |
| 0.1.0 | **Taylor–Hood P2/P1, coupled, Picard then Newton, sparse direct LU behind `LinearSolver`** | Stable without tricks; the brief |
| 0.1.0 | **Momentum in the Laplace form** (−μ∇²u, not the full stress divergence) | The pressure outlet is then the plain "do nothing" condition: fully developed flow leaves exactly, and the cylinder benchmark is defined this way. On a fixed wall the two forms give the same force |
| 0.1.0 | **Six crates** (`flow-core`, `-mesh`, `-solve`, `-post`, `-verify`, `-cli`), each depending only on those before it | The brief §4; the solver knows nothing of files or windows |
| 0.1.0 | **Boundaries hold lists of edges**; an edge with no boundary refuses the solve; "Wall the Rest" fills the gaps | One setting covers many edges; nothing is assumed silently |
| 0.1.0 | **Edits are `Op`s applied to a copy**; undo keeps whole models | A failed edit changes nothing (hardening standard); models are small |
| 0.1.0 | **Loading clamps** every value (`normalize`) and reads a damaged file part by part, with notes | Hardening standard; gravity may be very large (benchmarks set the Rayleigh number with it) |
| 0.1.0 | **Units: a small table by kind of quantity** in the engine, not Calc's whole unit algebra | Flow shows fixed kinds of quantity; the full engine is not needed. The window never converts by itself |
| 0.1.0 | **Fluid properties:** water from rounded handbook values of the IAPWS formulations (10 °C steps, interpolated); air as an ideal gas with Sutherland's law; oil as a typical ISO VG 10 mineral oil with ASTM D341 viscosity | Each value has a stated source; the table values were keyed from memory of standard handbooks and should be checked against a printed table before 1.0 |
| 0.1.0 | **The turbulence check blocks with an override**: Re > 4000 with an inlet, Re > 10 000 in a closed box, Ra > 10⁹; "Solve anyway" makes it a warning | The brief asks for a refusal in plain words; a laminar answer can still be instructive |
| 0.1.0 | **A fully developed inlet is one straight edge; its speed is the mean. Symmetry edges must be straight and axis-aligned** | Simplest sensible rules for 0.1; sloping slip edges need rotated unknowns |
| 0.1.0 | **Where boundaries meet, fixed walls win, then moving walls, then inlets, then symmetry** | A lid's corners belong to the side walls (no leak); an inlet's corners to the walls |
| 0.1.0 | **Mesh size field on a background grid**; refinement at walls (×0.5), corners that stick into the flow and lid corners (×0.25), wakes behind bodies (×0.5), growth 0.2 | Fast to look up; the brief's "walls, corners and the wake" |
| 0.1.0 | **Forces and wall heat flows from reactions**, with shared corner nodes integrated directly | The cylinder's drag is right to five digits on the example mesh; next to an inlet the plain reaction would include the inlet's pressure |
| 0.1.0 | **Drag is along the oncoming flow** (the mean direction through the inlets, else +x); lift is to its left | Works for any orientation |
| 0.1.0 | **Residuals are scaled per block by their largest value so far**, with a physical floor for continuity | A cavity heated from rest has no continuity residual to start with; without the floor the solver chased round-off |
| 0.1.0 | **Kovasznay flow is checked by its convergence rate**, not at round-off | Its solution is exponential: no polynomial element is exact for it |
| 0.1.0 | **The verification report is computed at release time and shipped** | The full suite takes minutes |
| 0.1.0 | **One shared build budget:** CI on `main` and pull requests only, concurrency cancel, docs ignored; heavy work nightly and at release; no macOS | FAMILY §9 |
| 0.1.1 | **One engine session (`flow_cli::Engine`) for the shell, the command line and the UI tests** | They cannot disagree; the UI tests drive the real mesher and solver through a line-protocol bridge |
| 0.1.1 | **Solving runs on a worker thread as a `Job`** that owns copies of the model, mesh and start state; its results are kept only if the model has not changed meanwhile | The window stays live; Stop is a flag read after every iteration |
| 0.1.1 | **Results live in memory, not in the `.dflow` file** | Examples solve in seconds; the file stays small and readable. Solve again after opening |
| 0.1.1 | **Benchmark tolerance: twice the Grid Convergence Index of the fine mesh, or the reference's stated accuracy when wider; when the three meshes do not converge steadily, three times the largest change between meshes** | The brief's rule, made usable on unstructured meshes: the cylinder's drag is so accurate that mesh-to-mesh noise exceeds its error, and the index then has no order to stand on (the safety factor of 3 is the one recommended when the order is unknown) |
| 0.1.1 | **The benchmark meshes are a coarser series than the examples'** (sizes ÷ 0.525, 0.79, 1.18 for the cylinder; ÷ 0.6, 0.9, 1.35 for the cavities) | Three refinements with ratio 1.5 that run in minutes; the error bands come from the data |
| 0.1.1 | **de Vahl Davis's Nusselt numbers are compared within his stated 1%** | His 1983 values are less accurate than this solver at Ra 10⁶ (8.800 against 8.825, which later studies also find); the band says so instead of hiding it |
| 0.1.1 | **The backward-facing step has no verdict** | Armaly's reattachment lengths are in a figure that could not be read; the computed lengths (2.85, 4.87, 8.00 step heights at Re 100, 200, 389) are reported under "Not verified" |
| 0.1.1 | **The stream-function minimum is searched inside elements**, not only at nodes | The node value alone was 4e-5 short of the published cavity value |
| 0.1.1 | **The brief's steps 2 to 6 ship as one release, 0.1.1** | They were finished together; the build budget says release in batches, and version numbers may not jump |
| 0.1.2 | **The family sidebar (66 px, icon + mono label, Setup first, groups split by rules), with the model tree kept beside it** | The user asked for the left pane of every Datum app; Plot has the same pair (sidebar + navigator), and the brief asked for the tree |
| 0.1.2 | **Ten views:** Geometry, Physics, Mesh, Solve, Results show the 2D view (each brings its ribbon tab, and a ribbon tab lights its view); Values, Plots, Checks, Verify are pages laid over the 2D view, which stays mounted | Pages need the width; the view keeps its zoom and layers underneath |
| 0.1.2 | **Setup is a step-by-step panel on the right, in the properties' place** (as in Datum Plan), opened by itself for a new blank model; picking anything shows its properties with "Back to Setup" | Datum Plan's pattern; the properties are still needed to type exact sizes while setting up |
| 0.1.2 | **The roadmap is written one three-number release per line**, from 0.1.3 to 1.0.0 (site.json, this file, File › Roadmap) | The user asked for the versions broken down to three numbers; small numbered releases (FAMILY §9) |
| 0.1.3 | **Reference values checked against the papers the user supplied**: Botella & Peyret (1998, Tables 6, 9, 10), de Vahl Davis (1983, Tables V and VII), Armaly et al. (1983). Each row's source names its table or figure; `confirmed` is "original paper" | The brief: values must be re-checked against the original papers before they gate a release |
| 0.1.3 | **The heated cavity's tolerance is de Vahl Davis's own estimated error per Rayleigh number** (0.1, 0.2, 0.3, 1%, his Table VII), not a flat 1%; his mid-plane velocity maxima are added | Read in the paper; the Nusselt numbers used are his cavity averages (Nu-bar), and his wall value Nu₀ differs from them by less than his error |
| 0.1.3 | **Armaly's measured reattachment lengths were digitised from Figure 14**, calibrated against its tick marks (3.05, 4.05, 6.62, 8.61 step heights at Re 100, 150, 300, 389); only Re < 400, where the authors found the flow two-dimensional | The numbers appear only in figures. Figure 14 is labelled x₃/S but below Re 400 only the primary eddy exists, and its values match Figure 4's x₁ |
| 0.1.3 | **The step's validation band is 10%, a judgement stated in the report** | The paper states no uncertainty. The band was set after the first comparison (6.3% at Re 100, 7.0% at Re 389); Armaly's own 2D computation gives about 8.05 at Re 389, beside 8.00 here, so the gap there is the experiment's three-dimensionality, as the authors say |
| 0.1.3 | **The cylinder (Schäfer & Turek 1996) stays "secondary sources"** | The file supplied held pages 547–548 only (the introduction); the definitions and results are on pages 549–566 |
| 0.1.3 | **The OpenAI "Finite Time Blowup for Navier–Stokes" paper (dated September 2026, supplied by the user) changes nothing in Flow** | It is a pure existence proof for 3D flow with an engineered force; it gives no computable flow or method, and 2D flows cannot blow up. At most a page in the teaching pack (0.9.0), once Flow has 3D and if the result is accepted |
| 0.1.4 | **Results are kept in the `.dflow` file** (option, on by default): the mesh and the solution under `results`, long arrays as little-endian bytes in base64 (`flow_core::pack`), exact and about a third the size of decimal text; the residual history and monitors as plain JSON | A model should open solved. Exact storage means the values, forces and fields read back bit for bit (tested) |
| 0.1.4 | **Stored results are used only if the model's fingerprint matches** (FNV-1a of the drawing, fluid, physics, boundaries, mesh and solver settings; not the view, probes or name); a stored mesh is checked (numbering, orientation, finite values) and its quality worked out again | Results must never be shown for a model they were not solved from; changing how results are shown keeps them |
| 0.1.4 | **Recovery copies do not keep results** | They are written every few minutes; results can be solved again |
| 0.1.4 | **Colour ranges are kept per field in the view** (`view.ranges`, SI), values beyond take the end colours, the legend marks them; the legend itself is the button | One range per quantity, so switching fields keeps each one's range; comparing models needs the same colours |
| 0.1.5 | **Arcs and rounded corners are engine edits** (`Op::ArcThrough`, `Op::RoundCorner`); the window only picks and previews | Geometry is part of the model; edits stay undoable and tested. Rounding renumbers the following edges and keeps their names, boundaries and local sizes; the new arc joins a boundary only when both sides share it |
| 0.1.5 | **`Geom::problem` checks crossings on the outline with arcs split into short pieces** (up to 6000 pieces) | An arc bent through another side was accepted and only failed in the mesher |
| 0.1.5 | **Streamlines are thinned per zoom**: offered middle-first (then quarters, eighths…), a line is left out when over 20% of it runs within 6 px of a line already drawn | Whole lines kept or dropped, spread over the flow; crowded lines hid the colours in long thin regions |
| 0.1.5 | **Contours are shaded with the element's quadratic shape functions** inside the four straight sub-triangles that cover it | True values instead of linear pieces; curved sides still follow their arcs |
| 0.1.5 | **Report pages lay themselves out** (`setReportFlow`): sections of blocks and tables, measured off screen at the body width, packed with 3% to spare; tables split between rows with their header repeated and "(continued)" | Fixed rows per page overflowed with long boundary names and wasted space on large paper |
| 0.1.6 | **A sketcher like Mesh's (since 0.1.9 Flow's own solver); 2D depth (0.1.6 to 0.1.13) before 0.2; no Python** | The user's decisions after the review of 2026-11-28 (`docs/PLAN-NEXT.md`) |
| 0.1.6 | **The cylinder is checked twice**: within the 1996 paper's intervals (Table 3: drag, lift, recirculation length, pressure difference) and against the authors' later ten-digit values within the Grid Convergence Index band | The paper gives intervals only; both are now in the report, each with its true source |
| 0.1.6 | **The window's 0.1.6 parts were built by a parallel worker (fork) while the sketcher engine was written**; the fork did not commit, the main session reviewed, tested and released | Two independent parts at once; one release gate |
| 0.1.6 | **Status badges sit above the view and the pages** (`.stagecol`), never one green "safe": Model, Solve and Balance are separate words | FAMILY: say what is known, not a verdict |
| 0.1.9 | **The sketcher is Flow's own** (`crates/flow-sketch`: `model`, `solve`, `regions`, `dims`): constraints as equations solved together by damped Newton (Levenberg–Marquardt) from the sketch as drawn; free sizes from the rank of the Jacobian, defined points from its null space; regions by cutting curves where they meet, trimming loose ends and tracing faces. No outside sketch code. The stored form is unchanged, so sketches saved by 0.1.7 and 0.1.8 open with their dimensions | The user's rule (2026-11-28): no code taken from other projects; solvers written from published methods. The copy used in 0.1.7–0.1.8 was removed |
| 0.1.7 | **Sketch in mm, model in m; edge name = curve id.** Seeding from shapes uses the edges' names as curve names where they can be; renaming an edge renames its curve on the next open. `follow` moves each boundary to every new edge with one of its old names; a boundary left with none is kept, empty, and listed (needs repair) | Boundaries survive dimension changes without extra bookkeeping; readable names stay |
| 0.1.7 | **The sketch is stored in the model (`Model.sketch`, the solver's own JSON) and finishing is one `Op::SetSketch`** (shapes, boundaries, sketch together; one undo). Opening uses the stored sketch only if its region still equals the shapes, else draws a new sketch from them | Shapes edited with the old tools must not be overwritten by a stale sketch |
| 0.1.8 | **Parameters live in the model** (`params`, `uses`, `sweep`; `flow_core::params`): values in SI, a use = target id + expression; every edit re-works the uses (strictly for `SetParams`, skipping vanished targets otherwise), so the model always agrees with its parameters. A driven value edited by hand snaps back: the window greys it | One source of truth; no hidden state between parameters and the model |
| 0.1.8 | **Our own small expression evaluator** (+ − × / ^ right-associative, unary minus below ^, brackets, pi, e, 13 functions), numbers in SI | No dependency for a few hundred lines; FAMILY keeps scripting languages out of the apps |
| 0.1.8 | **Sketch dimensions as targets (`dim:<id>`) are applied by `flow_sketch::with_params`**, and `flow_cli::sweep::edit` turns a `SetParams`/`SetSketch` that touches them into one `Op::Replace`, so it stays one undo step | flow-core cannot depend on the sketcher |
| 0.1.8 | **A sweep solves each value from scratch** with its own engine and records the monitors' final values (converged points only); its table is kept in the window, not in the file | Simple and independent points; meshes change with sizes. Keeping tables in the file can come later |
| 0.1.8 | **The sweep's verification row builds each point with the app's parameter code** (`params::with_value`) and its own solve; `sweep::run` itself is unit-tested against the same exact answer | flow-verify cannot depend on flow-cli (flow-cli uses it) |
| 0.1.9 | **History rewritten at the user's request**: the branch was rebuilt so that no commit holds the removed sketch code; the commits from the plan (2026-11-28) to 0.1.9 became one commit on the earlier history, then force-pushed. The old tags v0.1.6–v0.1.8 (and their releases) still point at the old commits until the user deletes them on GitHub | The user asked for no trace of outside code; tag changes are blocked from these sessions |
| 0.1.10 | **Tied unknowns (constraint elimination)** in the solver: `Setup::ties`, each x = Σ c·x_master + driven·λ + constant; a tied row is added to its masters' rows and its column to theirs (`Free::spread`, `fold`, `apply`); the Jacobian pattern is built from the elements when there are ties | One mechanism for slip at any slope (one velocity component follows the other) and periodic pairs (each node follows its partner); exact, no penalty |
| 0.1.10 | **Periodic pairs need matching nodes**: the mesher copies the partner's boundary points onto the following edge (the one with the larger id) and keeps constraint edges unsplit (spade `keep_constraint_edges`) when a model has a pair; the jump in pressure adds a load −Δp n on the following edge | With non-matching nodes the pressure forces of the two edges do not cancel (the periodic channel was then not exact); without the load the pressure jump is not balanced |
| 0.1.10 | **A periodic pair is one edit**: setting one boundary periodic sets its partner, pointing back, with the opposite drop | The user should not have to set both |
| 0.1.10 | **Shah & London parallel plates are read at Re 10 (H) and Re 40, Pe ≈ 280 (T)**; T from the decay of the mixed-mean temperature | At Pe 70 the axial conduction (λα/U ≈ 0.6%) biased the decay reading; Table 25 shows the developed value itself does not depend on Pe above about 30 |
| 0.1.11 | **Variable viscosity uses the symmetric stress form** ∇·(μ(∇u + ∇uᵀ)), constant viscosity keeps the Laplacian form | The Laplacian form is wrong when μ varies; keeping it for constant μ leaves every earlier result (and the outlets' natural condition) unchanged |
| 0.1.11 | **The shear rate is regularised as √(γ̇² + γ̇₀²), γ̇₀ = 10⁻⁴ × speed/length** (or 10⁻⁴/s) | A power law with n < 1 is infinitely thick where nothing shears; the change is confined to where the rate is that small (the channel tests agree to 1e-5) |
| 0.1.11 | **Only viscosity follows temperature** (from the built-in fluid's table, sampled every 0.25 K); density stays Boussinesq, conductivity and specific heat constant | Viscosity is by far the strongest temperature effect for liquids; the others can follow when needed |
| 0.1.11 | **The power-law cavity at n = 1.5 is checked against Neofytou's own Table 2** (centre-line velocity peaks, 200 × 200 QUICK); n = 0.5 against Li et al. (2014), whose stream-function values run about 1% weak (their Newtonian value −0.1023 against −0.1034), band 2% | The papers' own grid-converged numbers where they exist; the honest band where they do not |
| 0.1.12 | **Axisymmetric = weight r and hoop terms in the same assembly** (`Setup::axi`): every volume and boundary integral × r; ∇·u and ∇·v gain u_r/r, the viscous term μ u_r v_r/r² (2μ in the symmetric form), the shear rate the hoop strain; results integrate × r and total × 2π (`Values::scale`); Stokes's stream function for streamlines | One code path for plane and round; the plane results are bit-for-bit unchanged (all earlier checks pass) |
| 0.1.12 | **The axis is the x-axis (y = radius ≥ 0); its edge must be Symmetry**; a developed inlet touching the axis gets the pipe profile; the Reynolds length is the inlet's diameter | The usual convention; the check refuses what would be meaningless |
| 0.1.13 | **Boundary layers are built apart and stitched** (`flow_mesh::layers`): offsets of the wall points along averaged inward normals (lengthened at corners), quads split on the shorter diagonal; the triangulator fills inside the layers' top line, with constraint edges kept unsplit so nodes match; run ends slide along the next boundary, or stand free in the flow when it runs straight on; folds or crossings halve the thickness (up to 8 times) | Robust with spade's refinement (which would split thin triangles); exact node matching; no anisotropic Delaunay needed |
| 0.1.13 | **Thin elements with no angle over 100° are "stretched" (layer) elements**, counted apart from the angle figures | Right-angled thin triangles are good layer elements; slivers have a wide obtuse angle |
| 0.1.13 | **Adaptive refinement: Kelly's edge-jump estimator (velocity over its largest value, temperature over its range when heat is on); the elements holding half the error² are halved, the rest keep their size, as points of the size field (`MeshSettings::adapted`)**; the loop stops on the watched monitor's relative change, the cycles allowed, or before the element limit; the last cycle's engine becomes the app's (no extra solve) | A published, simple, robust estimator; sizes in the model make the mesh reproducible and the file self-contained |
| 0.1.13 | **Layers are off by default and described honestly**: on the report's laminar cases the quadratic elements resolve the layers without them, and layered solves are 5–7 times slower | Measured: cylinder Re 20 and heated cavity Ra 10⁶ gain nothing; Blasius plate not used as a benchmark (its leading-edge singularity made convergence uneven) |
| 0.1.14 | **Formulas are worked out by the engine at the nodes** with `params::Compiled` (read once, values by name: x, y, u, v, speed, p, T, vort, rho, mu, cp, k, then the parameters); field id `f:<name>`; where a formula has no value the node is NaN and left uncoloured | The window never calculates; one expression language for inlets, parameters and fields |
| 0.1.14 | **The flow across a line is integrated between the places it crosses element sides**, three Gauss points per piece, points outside the fluid counting nothing; normal to the right walking a→b; r-weighted and ×2π for round bodies | Exact for the quadratic velocity in straight elements; a line may stick out of the fluid |
| 0.1.14 | **Particle paths: steady flow, RK4 with a fifth of the local element size per step**, halved at the boundary then bisected onto it; ends: left (nearest boundary an inlet, outlet, pressure inlet or periodic), wall, loop (passes within a quarter element of its start after ten elements), stopped (speed under 10⁻⁶ of the largest), outside, limit (6 000 steps); the values table gives count and shortest/mean/longest time of those that leave | Simple, accurate (exact in Poiseuille flow); 200 particles take under half a second; residence time is what engineers ask of paths |
| 0.1.15 | **The guide is a committed PDF built from Markdown with Playwright** (`npm run guide`: build the window, take the screenshots on the tutorial solved by the real engine, print the PDF); the release copies it into `out/`, so it is in `SHA256SUMS.txt`; Help › Guide downloads this version's (else the latest), checks the checksum and `%PDF`, saves it in Downloads | FAMILY §10, as in Datum Plan; one source of truth; no network at release build time for the guide |
| 0.1.15 | **Tutorial notes live in the model** (`Model::tour`, one note per view in `TOUR_VIEWS`, at most 4 000 characters each); the tutorial is an ordinary example (`tutorial`) with boundary ids apart from the shape ids | Any model can carry notes; the tutorial is solved by the examples test like the rest |
| 0.2.0 | **Time stepping is BDF2 with Milne's error estimate (quadratic predictor), per-step error control in the RMS norm over the largest speed** | Second order, L-stable-like damping for abrupt starts, one Newton solve per step with the steady assembly; documented as per step (the error at the end is a few times the accuracy) |
| 0.2.0 | **The time settings sit inside the solver settings (`SolverSettings::time`), left out of the file while default** | Files and stored results from before 0.2.0 keep their fingerprint; one op (`set_solver`) edits them |
| 0.2.0 | **A march that stopped carries on from its last step (BDF1 again); one that reached its end starts from rest**; the summary keeps one residual row and one monitor row per step, `times` and `t` | Resume works as it does for steady solves; charts plot against time |
| 0.2.0 | **Boundary values are steady after an optional smooth ramp** (½(1 − cos πt/τ) on the driving share) | The Load machinery already scales every driving; time-varying boundaries wait for a use |
| 0.2.1 | **Steps reuse an earlier factorisation (chord Newton), factoring afresh when a step contracts by less than 4×; adaptive steps solve to max(tol, 10⁻³ × accuracy)** | The factorisation dominates; measured 3× faster with the same answers |
| 0.2.1 | **A longest step (default a hundredth of the run) caps adaptive steps** | Without it the error estimate grows steps through the onset of shedding and BDF2 damps the instability: the flow settled on the unstable steady state |
| 0.2.1 | **2D-2's largest lift is reported, not counted**: 0.982–0.985 (mesh and step converged) against the 1996 interval 0.99–1.01 as quoted by later work; the benchmark's results pages could not be reached (network) | Honest: no widened tolerance; counted once the later reference values are checked |
| 0.2.2 | **SUPG (Brooks & Hughes 1982) on momentum and heat, residual-based, τ of Tezduyar (1992) with h = the element length along the flow halved for P2; strong residual with the exact P2 Laplacian on straight elements (corners on curved); Jacobian without τ's derivative; off by default; plane only** | Consistent (exact solutions stay exact, Kovasznay orders kept); default off keeps every earlier result; the full h over-smoothed the layer, h/2 left 3% swings that die away |
| 0.2.2 | **The SUPG test function is τ (u·∇v), with no density (heat: no ρ cp)** | A units mistake found on the tutorial (water) is guarded by a verification row: same answer with water's density and heat capacity |
| 0.2.3 | **Frames are interpolated linearly between the accepted steps to evenly spaced times (state and residual), kept in memory (at most 400 MB) and not in the file**; showing one swaps it into the results, so every fetch reads that moment; one colour range over all frames (the stream function per frame) | Smooth playback whatever the steps; forces at a frame from the reactions; small files |
| 0.2.3 | **Save Frames: the shell asks once where the first frame goes and writes the others numbered beside it (`frames_target`, `save_frame`)** | One dialog for any number of frames; the window can only write PNGs there |
| 0.2.4 | **Heat in time: a start temperature, a heating ramp (fixed temperatures from the start temperature, fluxes scaled; convective walls unchanged), and the balance "conducted = carried + rate stored" with the rate from the stored heat per step (second-order three-point derivative)** | The energy equation already had its time derivative (0.2.0); the balance must not warn while a box warms |
| 0.2.5 | **Releases count up one by one from 0.2.5 (0.2.5, 0.2.6, …), the roadmap renumbered to match** | The user's choice (2026-12-26) |
| 0.2.5 | **2D-2's lift is compared with the FEATFLOW 2014 data, not the 1996 interval; band 0.5 % (the spread of the group's own drag maxima)**; references from the user's research summary marked secondary | The 1996 interval excludes the group's own later values |
| 0.2.5 | **Inlet formulas take t; a march re-works such inlets every step (`Setup::from_model_at` in the step hook) and sizes "converged" from the strongest inflow over the run; a march may be driven by its starting state alone** | sin(πt/8) is zero at the start; cooling from a hot start drives nothing at rest |
| 0.2.7 | **Wall heat flows at corners use the conductivity of the element they are integrated in** (solid or fluid) | A solid's corner shared with a convective edge was integrated with the fluid's k: the fin's base heat was 2.5 % low |
| 0.2.7 | **Interfaces include a fluid shape's edge covered by a solid (inside or along it) and solids side by side** | A fin standing on a plate, inside the channel |
| 0.2.7 | **No per-part "heat into the fluid" value yet** (done in 0.2.8) | Needs the interface flux from the residual split by part; the fin checks use a fin on its own |
| 0.2.9 | **The 2D-1 ten-digit values are cited as Nabh (1998) quoted by John & Matthies (2001)** (corrected from "the benchmark authors' results pages"); John & Matthies' own lift 0.010618937712 noted | The user's research read John & Matthies in the original |
| 0.2.9 | **The exchanger's fixed-wall-end rows (Table 2 panel II, κ_w = 2) counted within 1 %** | The paper's own 12-term and numerical values differ from its 22-term ones by up to 0.86 % there |
| 0.2.8 | **3D comes from Datum Mesh** (the user, 2026-12-28): its mapped and swept brick mesher, 10-node tetrahedra, quality report and Gmsh service are copied into Flow's own crates; the "3D decision" release is dropped (finite elements, as there); 3D meshing is 0.2.11, 3D flow 0.2.12, the rest one earlier | Meshing is done there; the time goes into the 3D solver |
| 0.2.8 | **Gmsh may be used, as in Datum Mesh: a separate program, never linked**, only for shapes our mesher cannot map or sweep (and to read STEP until the CAD tools come) | The user's choice to follow Datum Mesh |
| 0.2.8 | **Code copied from Datum Mesh is credited as "from Datum Mesh" only; where a copied folder carries its own licence file, that file is kept word for word beside it** (MIT/Apache ask for it), nothing added. The user will correct names in Datum Mesh later | The user's wish, within the licence |
| 0.2.8 | **A solid's heat into the fluid = −Σ over the nodes it shares with fluid elements of ∫_solid k∇T·∇Nᵢ** (its share of the discrete balance; steady exact, in time the stored heat at the interface is left out) | Exact to round-off on the layered wall; shares add up to the heating |
| 0.2.8 | **Surface efficiency = (mean T over sides facing fluid and convective edges − t_ref) ÷ (farthest T in the part − t_ref)** | Needs no heat-transfer coefficient; equals the classical fin efficiency for an even h (checked to 4e-5) |
| 0.2.8 | **The plan-view heat-sink example keeps its fixed-temperature fin; a side-view five-fin example added** | Seen from above, a fin's base and its heat are out of the drawing |
| 0.2.8 | **Option B: the heat-sink finishing is its own release, the roadmap after it shifted by one** | The user's choice (2026-12-27) |
| 0.2.6 | **Solid parts are shapes with `solid: Some(Solid)`, meshed with the fluid (one triangulation, elements tagged `Mesh::solid`); solid elements assemble conduction only; their nodes' velocities are fixed at zero and corner pressures no fluid element reaches are taken out of the unknowns (`Setup::pfix`)** | One temperature field, continuity of T and heat flow for free; no new unknown layout |
| 0.2.6 | **Outline points within 10⁻⁹ of the drawing's size are merged when meshing**; an edge along the outline of a shape of the other kind (fluid/solid) is an interface needing no boundary (`Model::interface`) | Shared sides produced slivers and gaps; interfaces were flagged as missing boundaries |
| 0.2.6 | **Quintero & Vera κ_w = 50 not counted** (0.5931 vs 0.5853, 0.9329 vs 0.9307; mesh- and Pe-independent) | Honest: cause unknown, the paper's table unchecked here. Our Δ_w = 10⁻² values lie close to the summary's Δ_w = 10⁻³ ones (0.5915, 0.9327): check the paper for a mix-up of rows |
| 0.2.9 | **Iterative solver = flexible GMRES(100), right-preconditioned, rows equilibrated (each ÷ its largest entry); stop when the true equilibrated residual ≤ 10⁻⁸ of the right-hand side (recomputed at restarts); at most 2000 iterations** | Momentum, continuity and energy have different units; restart 100 beat 20 and 50 on the cavity (286, 158, 80 iterations at 30 000 unknowns); 10⁻⁸ keeps Newton's convergence and the answers equal the direct ones to 10⁻¹³ |
| 0.2.9 | **Preconditioner: block upper-triangular [F̃ G C; 0 −S̃ 0; 0 0 K̃], applied as in Elman et al. (2006, eq. 2.6); it drops only E (energy against velocity, Newton only)** | Picard's temperature coupling then exact; full Newton F kept in the outer operator (the research brief) |
| 0.2.9 | **S̃⁻¹ = pressure convection–diffusion M_p⁻¹ F_p A_p⁻¹ (Kay, Loghin & Wathen 2002), P1 operators from the mesh and the current velocity, natural conditions on every boundary, one row held when no pressure is pinned; + γ M_p⁻¹ with grad-div. A_p by the direct LU** | Measured: LSC (scaled, consistent-mass diagonal) grew like 1/h on our P2–P1 triangles (54→106 at Re 1 with exact F), and a wall-weighted LSC from memory did not help; PCD with exact F was flat (46→47 at Re 1, 71→80 at Re 100). Holding inflow or outflow pressures (ET09's choices) made the cylinder worse or stall (403 / fail against 66). LSC stays for callers without pressure operators |
| 0.2.9 | **F̃⁻¹, K̃⁻¹ = smoothed-aggregation AMG (Vaněk, Mandel & Brezina 1996): θ = 0.08 on |a_ij|, greedy aggregates, P = (I − ω D⁻¹A)P₀, ω = 4/(3ρ) by power iteration, Galerkin Pᵀ A P to 2000 unknowns, direct LU there; ILU(0) smoothing; two V-cycles per application** | ILU(0) alone (even in RCM order) grew with h (F alone 57→111 iterations); AMG on F alone was flat (17→20). Gauss–Seidel smoothing diverged on the cylinder's graded mesh; ILU(0) smoothing converged; two cycles gave cavity Re 100 70→75→87 iterations as h halved twice (Re 400: 212→239→375) |
| 0.2.9 | **Auto: direct up to 300 000 unknowns, iterative above; the fallback to direct after a failed GMRES solve only up to 600 000 unknowns; the solve message says how many systems fell back** | Every existing model and verification case stays on the direct path (identical results); the direct solver is faster wherever it fits (cavity 123 000 unknowns: 20 s, 2.1 GB direct; 50 s, 0.75 GB iterative); above 600 000 the direct factors would likely not fit |
| 0.2.9 | **`SolverSettings::linear` (Auto/Direct/Iterative) left out of the file while Auto; the summary in the file gains `linear_iterations`/`linear_solves` only after an iterative solve** | Old files and stored results read and write as before |
| 0.2.9 | **Not done: boundary-adjusted LSC (Elman & Tuminaro 2009), augmented Lagrangian (Benzi & Olshanskii 2006; needs a coupled smoother), ILUT, Newton terms in F_p, parallel products** | Kept the release small; PCD + AMG was the combination that measured well |
| 0.2.10 | **Assembly by owners (`par::Plan`)**: the elements in Morton order of their centres, cut into parts of about 1 500 (at most 64 per thread; one part on one thread); every node belongs to the first part that holds it, with its unknowns' residual entries and Jacobian columns; a part assembles every element that touches what it owns, in the original order, and adds only to its own entries. Each entry is then summed by one thread in the serial order: **the residual and Jacobian equal the serial assembly to the last bit on any number of threads** (unit test on ten cases, and verification rows) | The research (C1) proposed chunk/triplet assembly with cached entry maps first, then colouring and atomics compared. Measured, cavity Newton Jacobian, release, this 4-core machine: 123 380 unknowns: serial (search) 0.46 s; owners 0.094 / 0.045 / 0.023 s on 1 / 2 / 4 threads; colouring (11 colours, same entry map, direct scatter) 0.115 / 0.060 / 0.042 s and not bitwise serial (99.1 % of entries equal). 1 007 432 unknowns: serial 4.1 s; owners 0.89 / 0.37 / 0.19 s; colouring 1.27 / 0.68 / 0.39 s. Owners redo 8–11 % of the elements (the parts' edges) but keep locality and need no barriers. Atomic scatter not tried: its sums depend on the schedule. Per-thread triplets not tried: more memory than the owners' lists |
| 0.2.10 | **Element-to-entry map**: per element and local pair, the entry's offset within its column (u16, 2 bytes): 109 MB at a million unknowns of plane flow; built once per run with the pattern, in parallel. Not with tied unknowns (a tie spreads one entry over several): there the parts search, as before | The search was most of the serial assembly's time (0.46 s against 0.094 s with the map on one thread) |
| 0.2.10 | **Iterative kernels deterministic**: products with row-compressed matrices by rows; dot products in fixed chunks of 4 096 summed in order; elementwise work in any split. The iterative answer is the same to the last bit on 1, 2, 3 or 4 threads (tests) | Reproducible results whatever the computer's core count; the cost is nil (the chunks are the parallel work) |
| 0.2.10 | **ILU(0) smoothing in parts: block-Jacobi ILU(0), parts of 8 192 consecutive rows (fixed by size, never by threads), after the velocity and temperature blocks are put in reverse Cuthill–McKee order (Cuthill & McKee 1969; George 1971); the pressure rows keep their order** | Level scheduling (Saad 2003, §11.6) was tried first: exact, 48 levels at 109 000 rows, but on 4 threads slower than serial (level-0 smoothing 0.90 s against 0.64 s: a level's rows are scattered over memory). Parts in the mesh's own order were far worse (random parts: GMRES slowed sharply). With RCM, iterations fell (cavity Re 100, 123 380 unknowns: 89 → 78 per system) and the solve went 48 → 32 s on 4 threads |
| 0.2.10 | **Column indices of the iterative solver's row-compressed matrices are u32** (the direct solver's column-compressed matrix keeps usize, as faer takes it) | Its smoothing and products are limited by memory bandwidth: cavity Re 100, 123 380 unknowns (tolerance 10⁻¹⁰): 4 threads 32 → 26 s, 1 thread 57 → 51 s, peak 0.55 → 0.47 GB; the same iterations (the arithmetic is unchanged) |
| 0.2.10 | **Iterations after RCM and block-Jacobi smoothing** (the 0.2.9 rows, rerun): cavity Re 100: 63, 68, 76 per system at 7 670, 30 404, 123 380 unknowns (0.2.9: 71, 77, 89); Re 400: 137, 164, 189 (0.2.9: 212, 239, 375); cylinder 2D-1 example mesh: 97 (0.2.9: 126); every iterative answer still equals the direct one to 10⁻¹³ or better | Recorded so the next change to the smoother can be compared |
| 0.2.10 | **GMRES without the preconditioned basis**: the preconditioner is a fixed linear operator, so right-preconditioned GMRES adds M⁻¹(V y) once per cycle (Saad 2003, Alg. 9.5) instead of keeping Z (Alg. 9.6): 8 N m bytes less, 0.8 GB at a million unknowns with m = 100. `fgmres` stays for a changing preconditioner. **The last matrix and preconditioner are freed before the next is built** | Peak at 123 380 unknowns 0.82 → 0.51 GB; at a million, 6.1 → 4.5 GB (3.9 GB with the u32 indices) |
| 0.2.10 | **Auto: direct up to 300 000 unknowns when the direct solver's estimated peak, 2.16 GB × (nnz / 3.53 M)^1.3, fits in 60 % of the memory available (Linux: MemAvailable and the control group's limit; Windows: GlobalMemoryStatusEx); iterative otherwise. A failed GMRES system falls back to direct up to 600 000 unknowns, and only if the estimate fits** | The fit is to the cavity at Re 100: 2.16 GB at 3.53 M nonzeros (123 380 unknowns), 5.70 GB at 7.4 M (258 821); no fixed bytes-per-unknown holds (fill grows faster than the matrix; research C3). Measured (4 threads): 123 380 unknowns direct 20–26 s / 2.16 GB, iterative 26 s / 0.47 GB; 258 821: direct 67 s / 5.70 GB, iterative 75 s / 1.14 GB; 493 214: direct could not allocate under a 12 GB limit (estimate 13 GB; an allocation failure ends the process, hence the guard), iterative 139 s / 2.13 GB; 1 007 432: iterative 290 s / 3.9 GB (tolerance 10⁻¹⁰, 6 systems, 128 GMRES iterations each). 300 000 stays the count: about where the two cross in time. Every verification case keeps its path (the cases name the direct solver, the linear rows name theirs), and every model up to 300 000 unknowns on a computer with the memory |
| 0.2.10 | **Threads: `SolverSettings::threads` (0 = every core, left out of the file while 0), the CLI's `--threads` (and `--linear`), Solver settings › Threads; the solve message ends "Solved on N threads."** A solve with a set count runs in its own thread pool (the direct factorisation too); with 0 in the shared one, as in 0.2.9 | The direct solver was no faster on more threads here (123 380 unknowns: 20.4 / 20.1 / 26.0 s on 1 / 2 / 4); it is left on every core so its answers stay as they were. Iterative, 123 380 unknowns (tolerance 10⁻¹⁰): 51 / 30 / 26 s on 1 / 2 / 4 threads (the verification table, tolerance 10⁻⁸: 44 / 29 / 23 s before the u32 indices): the smoother and products are limited by memory bandwidth, not cores |
| 0.2.10 | **The pressure Laplacian of PCD stays factorised directly** | At a million unknowns (about 112 000 pressures) its factorisation took 1.3–2.7 s per Jacobian and its solves a few per cent of GMRES's time: not the bottleneck, so AMG-preconditioned CG was not needed |
| 0.2.10 | **The window is sent the whole mesh and fields, not decimated** | Measured at 1 012 529 unknowns (224 298 elements): the mesh is 20.5 MB of JSON (0.06 s to write), a field about 5 MB (speed 0.02 s, pressure 0.01 s, the stream function 9.9 s: its own direct solve). In the real app (debug shell, Xvfb) the file opened solved, contours and streamlines drawn, within 30 s of launch (most of it the window starting; the release engine reads the file in 0.48 s); zoom, pan and switching the mesh lines on (224 298 elements) redrew in under half a second. Contours are rasterised to at most 3 million pixels, so their cost does not grow with the picture |
| 0.2.10 | **Mesh limit 500 000 triangles (was 200 000); file limit 256 MiB (was 64 MiB)** | 500 000 plane-flow triangles is about 2.2 million unknowns. The million-unknown cavity's file is 38.4 MB, written in 0.10 s, read back with its results in 0.47 s; the largest mesh with heat would be about 120 MB |
| 0.2.11 | **The 3D shape is model data: `Model::three: Option<Three>`** (left out of the file while None, so old files read and write unchanged), `Sweep3::Extrude { depth }` along +z or `Sweep3::Revolve { axis: x|y, at, angle }` about the line y = at (or x = at), angles in radians, one edit `Op::SetThree`; the region must lie on one side of the axis (it may touch it). Placing: extrude (x, y, f·depth); revolve about x: (x, at + r cos θ, r sin θ), r = y − at; about y: (at + r cos θ, y, −r sin θ), r = x − at (rotations, so nothing turns inside out) | The simplest form that covers channels, ducts, pipes, bends and rings; one shape for the whole drawing |
| 0.2.11 | **27-node bricks from Datum Mesh's mapped and swept mesher**, copied whole (`three/hex/`: geom, tfi, intervals, source, sweep, corpus) and changed only to keep all 27 points of its double-density grid (it kept 20) and to hand back raw elements; its corpus tests kept | The research (D1): Q2–Q1 needs the full 27-node Q2 velocity space; the fine grid already places face and centre points on the true surfaces |
| 0.2.11 | **10-node tetrahedra are Flow's own six-node triangles swept into prisms, cut into three by Dompierre's lowest-corner rule** (Datum Mesh's assembly code); every mid-node is the 2D mid-side node (or corner) carried to the middle level, so it lies on the swept true geometry | Conforming without any 3D Delaunay; curved sides exact on arcs and round the turn |
| 0.2.11 | **A tetrahedron with all four corners on the boundary is split at its centre into four** (new mid-nodes on the element's own map; faces unchanged), for swept, imported and Gmsh meshes alike; the method says how many | Boffi, Brezzi & Fortin (2008) Theorem 8.2: stability when every tetrahedron has an inner vertex. Sufficient, not necessary (Remark 8.3). The split can make slivers (smallest scaled Jacobian 0.01 on the duct in tetrahedra); a better cure is for later |
| 0.2.11 | **Automatic makes bricks when the region is one fluid shape with holes, clear of a revolve's axis, that maps or sweeps, and the bricks' smallest scaled Jacobian is at least 0.2; else tetrahedra, saying why** (`Mesh3::choice`) | Datum Mesh's rule (bricks or a sanctioned, never quiet fall-back), plus a shape gate: in the 2.5 × 0.41 duct Datum Mesh's plate-with-a-hole patches reached a scaled Jacobian of −0.32 |
| 0.2.11 | **A long rectangle with one round hole is cut across into a square block round the hole and plain blocks either side**, each meshed with the counts across the cuts and through the depth locked, nodes merged where they coincide (extrusions only) | The 3D cylinder benchmark's duct: scaled Jacobian 0.66–1.0, angles 44°–139° (3 056 bricks at the automatic size) |
| 0.2.11 | **Boundary faces are tagged `Edge { shape, edge }`, `Start`, `End` or `Named`**; Gmsh's meshes are tagged by where each face lies (on a cap, or on the sweep of the nearest 2D edge), imported ones by the file's named surfaces and node sets, the rest grouped where the surface turns under 35° (as Datum Mesh does) | 0.2.12 puts each 2D edge's boundary condition on its swept faces; the caps get their own boundaries then |
| 0.2.11 | **Gmsh is run by Flow's own small runner** (found under Options › Gmsh, then `DATUM_GMSH`, then the PATH; an OpenCASCADE script of the drawing's plane surfaces joined and cut, extruded or revolved; `-parse_and_exit`; 300 s limit; a temporary folder removed after) | Datum Mesh's Gmsh service lives in its `geometry/` folder, adapted from another project with its own notices; writing the 100 lines anew keeps the credit simply "from Datum Mesh" for what was copied |
| 0.2.11 | **The 3D mesh is kept in the engine, not in the .dflow file**; one made from the drawing is shown only while the shapes, 2D mesh settings and 3D shape are those it was made from (a fingerprint), an imported one until another model is opened | Like results before 0.1.4: small files, no stale mesh; storing it can come with 3D results in 0.2.12 |
| 0.2.11 | **The 3D view is Flow's own, drawn on a 2D canvas (faces painted back to front, flat shading, element edges drawn with their faces), not three.js** | No new dependency; works with no graphics card (the real-app check runs on a virtual display, the UI tests in headless Chromium); the controls follow Datum Mesh's (left turn, right pan, wheel zoom) |
| 0.2.11 | **Auto 3D size: about 3 000 bricks or 6 000 tetrahedra; tetrahedra take the model's 2D mesh settings at that size, local sizes no finer than half of it, no boundary layers; layers through the depth or round the turn from the size, at least π/8 per layer round a revolve** | Small enough to see and check; 0.2.12 will want finer meshes and can set the size |
| 0.2.11 | **A 3D model is refused by the checks: "solving in 3D comes in 0.2.12"**; the 2D results do not depend on the 3D shape, but any edit of it drops them as any edit does | Said plainly before solving, as the brief asks |
| 0.2.11 | **Display kinds `volume` (m³, ft³) and `angle` (°) added** to `flow_core::units` | The revolve angle and the mesh volume |
| 0.1.0 | **The window shell was built by a parallel worker session from Datum Plan's shell**, with a bridge so UI tests drive the real engine | Speed; the engine and the shell meet only at `wire::Out` and `Op` |

## 3. Roadmap

Every release is one small three-number version (FAMILY §9); each line below is one release. From 0.2.5 the releases count up one by one (0.2.5, 0.2.6, 0.2.7, …), at the user's choice (2026-12-26); themes are named in the lines, not the numbers.

| Version | Scope | State |
| --- | --- | --- |
| 0.1.0 | Skeleton: window, drawing, fluid, boundaries, files, updater, CI, release with provenance | ✅ |
| 0.1.1 | Mesh, checks, solve, results, heat and buoyancy, examples, verification report, exports, DXF, `flow-cli` | ✅ |
| 0.1.2 | The family sidebar (Setup first, then Geometry, Physics, Mesh, Solve, Results, Values, Plots, Checks, Verify), the step-by-step Setup panel, the Values, Plots, Checks and Verify pages; the roadmap in three-number releases | ✅ |
| 0.1.3 | **Reference values from the papers:** the cavity and heated-cavity values checked against the original papers (the cylinder's still to do: its paper's later pages); the backward-facing step compared with the measurements of Armaly et al. (1983); the heated cavity's velocity maxima | ✅ |
| 0.1.4 | **Results kept with the model:** results saved in the .dflow file, so a model opens solved; a manual range for the colour legend; `flow-cli --save` | ✅ |
| 0.1.5 | **Drawing and the report:** Arc Side and Round Corner tools; outlines checked with their arcs; streamlines thinned per zoom; contours shaded with quadratic values; report tables flow over pages | ✅ |
| 0.1.6 | **From Mesh, the window:** status badges, results tree with ranges, Tables (boundaries, probes, lines, monitors) typed in place with paste, findings that select what they are about, hints that close, examples in folders | ✅ |
| 0.1.7 | **The sketcher**: dimensions and constraints; boundaries follow edges by name; "needs repair" | ✅ |
| 0.1.8 | **Parameters and sweeps** with a table and chart | ✅ |
| 0.1.9 | **Flow's own sketch solver**: the outside sketch code removed; constraints solved by damped Newton, regions traced, dimensions laid out, all Flow's own | ✅ |
| 0.1.10 | **More boundaries:** flow-rate and pressure inlets, profiles by formula or table, convective walls, sloping symmetry and slip, periodic | ✅ |
| 0.1.11 | **Fluids:** temperature-dependent viscosity; power law and Carreau | ✅ |
| 0.1.12 | **Pipes and nozzles:** axisymmetric flow | ✅ |
| 0.1.13 | **Adaptive meshes and boundary layers** | ✅ |
| 0.1.14 | **Results:** formulas over fields, flow across any line, particle paths | ✅ |
| 0.1.15 | **Guide and tutorial** | ✅ |
| 0.2.0 | **Time-dependent flow:** time stepping, with the step size chosen for accuracy; verified against flows that start from rest and have an exact answer | ✅ |
| 0.2.1 | **Vortex shedding:** the cylinder in a channel at Re 100: the benchmark's largest drag and lift and its Strouhal number in the verification report | ✅ (largest lift reported, not counted) |
| 0.2.2 | **Faster flows:** stabilisation for flows where convection dominates, so coarser meshes stay smooth | ✅ |
| 0.2.3 | **Animations:** play the flow through time; monitors plotted over time; save frames as pictures | ✅ |
| 0.2.4 | **Transient heat:** heating and cooling over time, with natural convection | ✅ |
| 0.2.5 | **Checks from the reference research, and inflow that changes in time:** the cylinder at Re 100 against the benchmark's 2014 data; John (2004) case 2D-3; a slab cooled by a fluid; the references keyed in | ✅ |
| 0.2.6 | **Heat through solids:** solid parts beside the fluid, heat passing through both | ✅ |
| 0.2.7 | **Heat-sink cases:** fins with their own conduction, and their benchmarks | ✅ |
| 0.2.8 | **Heat-sink finishing:** the heat each solid part gives the fluid and its surface efficiency in Values; a heat sink with five fins | ✅ |
| 0.2.9 | **Iterative solvers:** iterative linear solvers with preconditioners, for models too big for the direct one | ✅ |
| 0.2.10 | **Bigger models:** assembly on every core; meshes of a million unknowns | ✅ |
| 0.2.11 | **3D meshing, from Datum Mesh:** 3D shapes from the 2D drawing (extruded, revolved), Datum Mesh's mapped and swept bricks (27-node for Taylor–Hood) and 10-node tetrahedra, its mesh quality report, Gmsh as a separate program for other shapes, mesh import | ✅ |
| 0.2.12 | **3D flow and the first 3D cases:** Taylor–Hood in 3D; the 3D cavity and the 3D cylinder benchmarks | ⬜ |
| 0.2.13 | **External solver: SU2:** write SU2 cases, run SU2 as a separate program you install, read the results back | ⬜ |
| 0.2.14 | **External solver: OpenFOAM:** the same for OpenFOAM | ⬜ |
| 0.2.15 | **Turbulence: one equation:** wall distance and the Spalart–Allmaras model, verified on published cases | ⬜ |
| 0.2.16 | **Turbulence: two equations:** the k-ω SST model, verified on published cases | ⬜ |
| 0.2.17 | **Turbulence checks:** flat plate, bump and step cases in the verification report | ⬜ |
| 0.2.18 | **Large eddy simulation:** 3D, time-dependent; Smagorinsky and dynamic sub-grid models; turbulent channel flow against published direct simulations (added at the user's request, 2026-11-28) | ⬜ |
| 0.2.19 | **CAD tools and STEP import, from Datum Mesh:** joining and cutting solids, fillets, STEP files | ⬜ |
| 0.2.20 | **Family links in:** geometry from Datum Layout; line data from Datum Schema | ⬜ |
| 0.2.21 | **Family links out:** pressures and temperatures into Datum Mesh | ⬜ |
| 0.2.22 | **Teaching pack:** guided lessons on the classic cases, each with its theory and reference data | ⬜ |
| 0.2.23 | **What went wrong:** a mode that shows the common mistakes in a setup and what they do to the answer | ⬜ |
| 1.0.0 | **Version 1:** full verification and validation report, user guide, signed installer | ⬜ |

## 4. Session log

### 2026-11-12: Session 1 (the brief, the engine, 0.1.0)
- Read the hub (FAMILY, MEMORY, status, brand, brain) and the reference apps; wrote `CLAUDE.md`, this file and `docs/PLAN-0.1.md`.
- Engine: `flow-core` (model, ops, file, fluids, units, examples, hardening tests), `flow-mesh` (mesher with refinement, quality, checks), `flow-solve` (Taylor–Hood assembly, sparse LU, Picard and Newton, continuation), `flow-post` (fields, stream function, probes, integrals, VTU, CSV).
- First measurements, before any tuning: cylinder benchmark drag coefficient 5.57957 (published 5.57954) on the example mesh in 4 s; cavity Re 1000 stream-function minimum −0.118930 (published −0.118937); heated cavity Nusselt 1.118, 2.245, 4.522, 8.825 at Ra 10³ to 10⁶ (published 1.118, 2.243, 4.519, 8.800). 190 000 unknowns with heat solve in two minutes on four cores.
- The window shell (ribbon, File page, Options, updater, drawing, fluid and boundary editing, 77 UI checks) from Datum Plan's shell.
- Released 0.1.0.

### 2026-11-12: Session 1, continued (0.1.1: mesh, solve, results, verification)
- `flow_cli::Engine`: one session for the shell, the command line and the UI tests (mesh, check, solve as a job on a worker thread, fields, values, exports). The shell's commands and the tests' bridge both call it.
- `flow-verify`: exact solutions (Couette, Poiseuille, conduction) at round-off; orders of accuracy 2.97, 2.04, 2.99 (manufactured solution with flow, heat and buoyancy) and 3.00, 2.04 (Kovasznay); benchmarks with Grid Convergence Index bands: cylinder (drag 5.57958 against 5.57954), cavity Re 1000 (stream function −0.1189355 against −0.1189366, eddy centre and six centre-line velocities), heated cavity Ra 10³ to 10⁶ (Nusselt 1.1178, 2.2448, 4.5216, 8.8251). 35 checks plus a regression row against 0.1.0, all pass; the record is built into the app and written to `docs/VERIFICATION.md`.
- A research pass tried to confirm every reference value: the session's network could reach no original paper, so all are marked "secondary sources" (the cylinder values were read in the benchmark authors' own code; the cavity tables agree across four independent transcriptions). Armaly's step lengths could not be confirmed at all, so the step has no verdict.
- Fixed while testing: residual scaling for a fluid starting at rest (the heated cavity stalled against round-off); wall forces next to an inlet (corner nodes are now integrated directly); loading clamped gravity and broke the Ra 10⁵ and 10⁶ examples.
- Measured: every example solves in under 25 s (most in under 5 s) and conserves mass to round-off; 259 000 unknowns solve in 53 s on four cores; mesh independence of the examples' key numbers within 1%.
- The window's mesh, checks, solve, results, values, exports and verification views (a second parallel worker session): 119 UI checks against the real engine. The real app was run under Xvfb: the cylinder solves through the worker thread and its events.
- DXF import (lines, arcs, circles, polylines), `flow-cli`, PDF report, four screenshots for the site.
- Released 0.1.1. The brief's steps 2 to 6 shipped together (see Decisions).
- **Cut or not done:** nothing from the brief's cut list was cut (DXF import, the heat-sink example, VTU export and vorticity contours are all in). Not done: the guide and Help › Tutorial (FAMILY §10, not in the brief); multi-document tabs; a drawn-arc tool (arcs are typed as a bulge); Windows/macOS test jobs in CI (the build budget asks for Linux only; Windows runs nightly and at release).
- **2-minute demo:** File › Examples › Flow past a cylinder, Re 20 → Home › Solve (about 5 s: watch the residuals fall) → Results: speed contours with streamlines; Results › Values: "Drag on the cylinder" 0.01116 N (× 500 = drag coefficient 5.58) → Help › Verification: 36 of 36 checks pass, the cylinder row among them.

### 2026-12-17: Session 3, continued (0.1.14: formulas, flow across lines, particle paths)
- 0.1.13 released (run 50010256221).
- Model: `FieldFormula`, `FIELD_VARS`, `FORMULA_KINDS`, `Model::formulas`, `Seed`, `Model::seeds`, `View::paths`; ops `SetFormulas` (checked by compiling against the field names and parameters) and `SetSeeds`; both keep the results. `params::Compiled` (an expression read once, worked out with values by name).
- Post: `fields::formula`; `paths.rs` (`across`, `trace`, `paths`, `seed_points`); VTU takes extra fields. Engine: `field(m, id)` with `f:` ids, `field_ranges(m)` with formulas, `paths`, `across`, values table groups "Plot lines" and "Particle paths", `vtu(m)`. Shell and bridge: `paths`, `across`.
- Window: Results › Seed Line, Paths (on/off), Formula; Properties › Fields from formulas (add, change, show, remove) and seed lines with their particle count; paths drawn with equal-time dots and arrowheads; the flow across a line beside its chart and in the Results tree; formulas in Colour by, the field menu and the tree; help cards `paths` and `formulas`, `probes` updated.
- Verification: 6 new rows (flow across a straight and a slanting line in the channel 4e-16 and 2e-15, across a slanting line in a round pipe 1e-15, particle time 1.2e-8, formula 2e-14, cylinder line 6.5e-6).
- 13 new UI checks (255 in all). Checked in the real app: the Cylinder example with two seed lines, a line behind it and a total-pressure formula opens solved and draws them.

### 2026-12-17: Session 3, continued (0.1.13: adaptive refinement, boundary layers)
- New container: npm packages, cargo-deny, xdotool and the GTK/WebKit libraries reinstalled; `~/.cargo/config.toml` now only `incremental = false` (the shared target folder is gone).
- Mesher: `layers.rs` (build, fold and crossing checks, free run ends), stitched into `mesh()`; adapted sizes in the size field; `Quality::stretched`. Post: `fields::kelly`, `fields::adapted_sizes`. CLI: `adapt::run` (cycles, progress, stop), `Engine::adapted_sizes`. Shell: `adapt_start` (worker thread, `adapt-progress`, `adapt-done`; the model takes the sizes in one undo step and keeps the last mesh and results). Bridge: `adapt`.
- Window: Mesh › Boundary layers, Mesh › Adaptive refinement (watch, tolerance, cycles, most elements, Refine, the cycles' table, Clear), layer elements in the quality panel, help cards.
- Measured before deciding: cylinder drag, uniform 2 693/7 739/12 698/24 011 elements → errors 3.4e-5/6.1e-6/1.6e-5/7.8e-6; adaptive from 3× coarser 1 540/4 293/12 747/37 723 → 1.4e-4/1.1e-5/5.0e-6/1.2e-7. Layers gave no gain on the cylinder or the heated cavity.
- Verification: 3 new rows (layered Poiseuille exact; layered heated cavity Ra 10⁶ Nu 8.821, 0.24%; adaptive cylinder drag 1.2e-7).
- 7 new UI checks (242 in all).

### 2026-12-10: Session 3, continued (0.1.12: axisymmetric flow)
- Model: `Physics::axisymmetric`; Reynolds length = the inlet's diameter. Solver: r-weighted integrals and hoop terms (Laplacian and symmetric forms, Newton terms, grad-div), r-weighted boundary loads; pipe inlet profile; flow-rate inlets by 2π ∫ r ds. Results: `Values::scale` (2π or depth), r-weighted boundary integrals and corner forces; `fields::stream_function_of(.., axi)`; the engine remembers whether results are of a round body. Check: the region above the axis, the axis a symmetry line.
- Window: Physics › Shape of the model › Axisymmetric (depth hidden), the axis drawn and labelled, Values says "whole round body", help card. Example: Pipe with a sudden expansion.
- Verification: Hagen–Poiseuille periodic (3.5e-14) and with a developed inlet (2e-16); pipe Nusselt H 4.36395 vs 48/11 (7e-5), T 3.6596 vs 3.6568 (8e-4), Shah & London Chapter V.
- 6 new UI checks (235 in all).

### 2026-12-10: Session 3, continued (0.1.11: non-Newtonian fluids, viscosity with temperature)
- Model: `Fluid::viscosity` (`Viscosity::{Newtonian, PowerLaw, Carreau}` with `at` and `problem`), `Fluid::mu_follows_t`; checks on edit and load; the law kept across presets and through the fluid-temperature parameter; Reynolds number from the viscosity at speed/length.
- Solver: viscosity per quadrature point from the shear rate (regularised) and the temperature (`MuTable`), symmetric form, Newton terms dμ/dγ̇ and dμ/dT.
- Window: Fluid › Viscosity (behaviour, K and n, or μ₀, μ∞, λ, n; viscosity follows temperature, with a note while Heat is off); help card. Example: Cavity, shear-thinning fluid.
- Verification: power-law channel n = 0.5 and 1.5 (1e-5), Couette with μ(T) (4e-6), power-law cavity against Neofytou (2005) n = 1.5 (0.02–0.04%) and Li et al. (2014) n = 0.5 (centre within 0.003; stream function 1.6%, within its 2% band).
- Disk: the debug folder reached 19 GB and filled the allowance; incremental builds are now off in `~/.cargo/config.toml` (`incremental = false`) for these sessions.
- 7 new UI checks (230 in all).

### 2026-12-10: Session 3, continued (0.1.10: more boundaries)
- Model: `BcKind::PressureInlet`, `BcKind::Periodic { partner, pressure_drop }`, inlet `rate`, `formula`, `table` with `Profile::Formula`/`Table`, `HeatBc::Convective { h, t_inf }`; validation in edits and on load; parameter targets for the new values; `params::eval_at` (s, x, y).
- Solver: ties (slip at any slope, periodic), convective (Robin) heat in residual and Jacobian, pressure-jump load, flow-rate and formula/table inlets. Mesher: periodic point copies. Checks: periodic partners, formula, straight edges; sloping symmetry allowed. Values: heat through convective boundaries.
- Window: the boundary panel (flow rate, profile list, formula, table pasted, pressure inlet, periodic partner and drop, heat to the outside), Tables, the tree, the PDF report text (`bcText`), Physics › Pressure Inlet, help. Example: Row of cylinders, one section.
- Verification: 7 new rows (periodic channel, slip at 30°, convective conduction ×2, flow-rate inlet, pressure inlet, row-of-cylinders drag balance) and 2 Shah & London rows (Nu_H 8.2351 vs 8.2353, Nu_T 7.5385 vs 7.5407).
- Found: the periodic channel was first not exact (non-matching nodes; then the missing pressure-jump load); fixed both, it now converges in one Stokes step. The row-of-cylinders drag balance holds to 3e-5 only (weak mass conservation of Taylor–Hood), so its band is 1e-4, said in the row.
- serde_json 1.0.157 for three advisories (one a stack overflow on hostile input).
- 17 new UI checks (223 in all).

### 2026-12-10: Session 3, continued (papers received)
- The user sent a zip of the papers: Shah & London (1978) Chapters II, V and VI; Neofytou (2005); Li, Hong, Shi & Chai (2014, power-law cavity); the Schäfer & Turek benchmark report; and the papers already on file. All read; the values each release will use, with their equations and tables, are in `docs/REFERENCES.md`. Still missing: John (2004, optional now), Salari & Knupp (2000, optional), the LES papers (0.7.3).

### 2026-11-28: Session 3, continued (0.1.9: Flow's own sketch solver; history cleaned)
- The user's rule: no code from other projects; solvers from published methods and our own code. The only outside code was the sketch solver copied for 0.1.7. Replaced by Flow's own (`crates/flow-sketch/src/{model,solve,regions,dims}.rs`, about 1 500 lines instead of 67 000): constraints as equations, solved together by damped Newton (Levenberg–Marquardt) with a central-difference Jacobian, dense; free sizes = unknowns − rank of the Jacobian, defined points from its null space (reduced row echelon form); dragging holds the point at the cursor, else lets the constraints pull it back the least; regions: curves cut where they meet, loose ends trimmed, faces traced with the interior on the left, groups nested by containment. The stored form is unchanged: sketches saved by 0.1.7 and 0.1.8 open with their dimensions (a test keeps a 0.1.7 sketch); they are matched to the model's shapes by edge midpoints, in any order.
- Removed: `vendor/`, the git dependency, its `deny.toml` exception and `NOTICE` lines, and every mention in docs and code. 17 sketch tests (4 new), 212 UI checks, checked in the real app.
- Release renumbered: boundaries 0.1.10, fluids 0.1.11, pipes 0.1.12, adaptive meshes 0.1.13, results 0.1.14, guide 0.1.15.
- History: at the user's request the branch was rewritten so no commit holds the removed code (see Decisions). The tags v0.1.6 to v0.1.8 and their releases can only be removed by the user on GitHub (tag changes are blocked from these sessions).

### 2026-11-28: Session 3, continued (roadmap: LES added)
- The user asked whether Flow has LES (no: laminar only) and asked for it on the roadmap: 0.7.3, after 3D (0.5) and the RANS models (0.7.0–0.7.2), since LES needs 3D time-dependent flow.

### 2026-11-28: Session 3, continued (0.1.8: parameters and sweeps)
- Engine: `flow_core::params` (Param, Use, Sweep, targets, expressions, apply, with_value; normalize drops damaged ones), `Op::SetParams`, `Op::SetSweep`; `flow_sketch::{dim_targets, with_params}`; `flow_cli::sweep` (edit, targets, run with progress and stop, csv); `flow-cli sweep`. Shell: `targets`, `sweep_start` (worker thread, `sweep-progress`, `sweep-done`; Stop shares the solve's flag), `sweep_table`, export "sweep". Bridge: the same.
- Window: `ui/src/params.tsx` (Parameters table with uses; Sweep page with values as a list or a range, progress, table, a chart per monitor, CSV), Solve › Study group, Tell Me, help cards, driven cells greyed in Tables.
- Verification: a new tier-1 row (channel pressure drop over a five-value sweep, exact).
- Found while testing: `tables.tsx` → `params.tsx` → `simui.tsx` → … → `tables.tsx` is an import cycle, so the Parameters entry of the Tables list was undefined at load ("C is not a function" when the tab opened): the entry is now built lazily. Errors named targets by id; now by their label.
- 14 new UI checks (212 in all); the sweep run in the real app under Xvfb on the shell's worker thread.

### 2026-11-28: Session 3, continued (0.1.7: the sketcher in the window)
- Shell and bridge: `sketch_open`, `sketch_cmd`, `sketch_view`, `sketch_finish`, `sketch_cancel`, all through `flow_cli::sketch::command` so both run the same code; the open sketch closes when the model is replaced.
- Window: Geometry › Sketch (and Tell Me), `SketchOverlay` in the view (tools, constraint buttons for the picked items, Measure only, Construction, Delete, status, Undo, Redo, Finish, Cancel), dimensions drawn by the solver's own layout (placed away from the sketch's middle) and typed in place, the model's edges hidden while sketching, Ctrl+Z and the toolbar's Undo act in the sketch. Help card "Sketch".
- Found while testing: `sketch.tsx` and `canvas.tsx` import each other, and a zoom watch at module level read the canvas before it existed (the window did not start): the watch now starts on the first open.
- 15 new UI checks (198 in all): opening names lines after their edges, a dimension typed in place doubles the channel, a conflicting constraint is refused, Finish keeps every boundary on its edges, one Ctrl+Z undoes, the sketch reopens with its dimension, a circle becomes a body, Ctrl+Z in the sketch, Cancel. Checked in the real app under Xvfb.
- Not done: sizes typed while drawing (Mesh's W/H boxes), box select, right-click menus, polygon and slot tools; dragging a dimension's value to move it. Left for later releases.

### 2026-11-28: Session 3, continued (0.1.6: the window from Mesh; the sketcher's engine)
- 0.1.6 (a parallel worker, reviewed and released here): status badges (Model, Solve, Balance) above the view and pages; the Results tab of the tree with each field's range (`Engine::field_ranges`, shell and bridge `field_ranges`); Tables (boundaries, probes, lines, monitors) typed in place, with paste and undo; Checks findings with level and fix that select their subject; hint cards (`ui/src/hint.tsx`); examples in folders with a search (`examples::FOLDERS`). 183 UI checks pass; checked in the real app under Xvfb (badges, hint, tree tabs on a solved channel).
- The sketcher's engine for 0.1.7: an outside sketch solver (removed again in 0.1.9, replaced by Flow's own), `crates/flow-sketch` (Session, Cmd, view, outline, seed, follow, SketchMode), `Model.sketch`, `Op::SetSketch`; 12 tests, among them the planned one (a dimension change keeps every boundary). The window side, `ui/src/sketch.tsx`, is written and type-checks; it is wired in 0.1.7.
- `cargo deny` failed on two new advisories in Tauri's tree (cookie, url): updated to 0.18.3 and 2.5.9.
- The cylinder test found its drag row by position; now by name (the interval rows come first).
- Correction told to the user about the size of Mesh's sketcher (later replaced by Flow's own, 0.1.9).
- Disk: the shared target folder filled the session's allowance once; incremental caches cleared.

### 2026-11-28: Session 3, continued (the user's decisions; papers checked)
- Decisions (the user): a sketcher with constraints and dimensions (option A); 2D depth first, 0.1.6 to 0.1.13, before time-dependent flow; no Python, scripting by parameters, sweeps and `flow-cli` (decided by Claude at the user's request).
- Papers supplied and checked: Schäfer & Turek (1996, the full paper): geometry, fluid, inflow, coefficient definitions and the 2D-1 intervals (Table 3) confirmed, and new rows check Flow against each interval, the recirculation length included; the ten-digit reference values are not in the paper (they are the authors' later reference computation). Kovasznay (1948): the velocity solution and λ confirmed (eqs. 9b, 11b, 11c, Fig. 2 at R = 40); the paper gives no pressure. Celik et al. (2008): the procedure and Table 1 confirmed; all three of its worked examples are now tests.

### 2026-11-28: Session 3 (review: where Flow stands, what Mesh added, the tools used worldwide)
- The user asked, after a break, for a review before more building: improvements from Datum Mesh (0.10.0 to 0.10.14), a comparison with widely used CFD tools (commercial and open source, given in the chat with names; the repository keeps none), a plan, and the papers still needed. Guide and tutorial wait.
- Written: `docs/PLAN-NEXT.md` (gaps, what to take from Mesh, releases 0.1.6 to 0.1.14 proposed, three decisions for the user, papers). Nothing built; the roadmap is changed only after the user's answers.

### 2026-11-18: Session 2, continued (0.1.5: arcs, rounded corners, contours, streamlines, flowing reports)
- Engine: `Op::ArcThrough`, `Op::RoundCorner` (with renumbering of edges, boundaries and local sizes), `bulge_through`, `arc_mid`, outline crossings checked with arcs; tests of each against exact geometry.
- Window: Arc Side and Round Corner tools with previews, streamline thinning, quadratic contour shading, self-laying-out report pages; 8 new UI checks.
- Released 0.1.5.

### 2026-11-18: Session 2, continued (0.1.4: models open solved; colour ranges)
- Engine: `flow_core::pack` (exact base64 arrays, the fingerprint), `file::read_all`/`write_with`, `flow_mesh::rebuild`, `Engine::to_file`/`from_file`; the shell keeps results on Save and restores them on Open (option), the bridge and `flow-cli --save` likewise.
- Window: models arrive with their mesh and history; the colour range dialog (legend click, properties row); help.
- Tests: an exact round trip of the heat sink (values, fields, history, mesh angles), refusal of changed or damaged results, hostile ranges on loading, the command line's --save and resume; 7 new UI checks.
- Released 0.1.4.

### 2026-11-18: Session 2, continued (0.1.3: the reference values from the papers)
- The user supplied Botella & Peyret (1998), de Vahl Davis (1983), Armaly et al. (1983) and the first two pages of Schäfer & Turek (1996). Every cavity value matched the original tables; the heated cavity's Nusselt numbers are his cavity averages; Armaly's geometry and Reynolds number match the Step example.
- Armaly's measured lengths were digitised from Figure 14 by calibrating pixels against the tick marks. A mesh and inlet-length study showed the computed lengths converged to 0.3% (2.86, 3.91, 6.64, 8.00), and found a bug in reading the reattachment point on fine meshes (a corner eddy), fixed.
- New rows: mid-plane velocity maxima of the heated cavity (8), the step against experiment (4). 48 of 48 pass.
- The user also supplied a paper claiming finite-time blowup for 3D Navier–Stokes (see Decisions): read, reported, no change to the plan.
- Released 0.1.3.

### 2026-11-18: Session 2 (0.1.2: the sidebar, Setup, the roadmap in three-number releases)
- The user confirmed 0.1.1 works on their computer (the first run of the Windows installer and app), and asked for the versions broken down to three numbers and for the left pane of every Datum app, both in 0.1.2.
- The sidebar (from Datum Plan and Datum Plot), the Setup panel (from Datum Plan's pattern) and four pages; 14 new UI checks (133 in all).
- The roadmap: one line per release from 0.1.3 to 1.0.0.
- Released 0.1.2. Still owed for 0.1.3: the reference values against the original papers, which needs the papers or network access to them.

### 2026-12-17: Session 3, continued (0.1.15: guide and tutorial)
- 0.1.14 released (run 50020013152).
- Model: `Model::tour` and `TOUR_VIEWS`; the `tutorial` example (a warm rod in a slow water channel: parameter U drives the inlet, three monitors, a probe, a line across the wake, a seed line, a formula, a sweep of U, a note on all ten views). Measured (debug bridge): Re 47.8, converged in 7 iterations, 46 927 unknowns; heat from the rod 381.2 W/m, carried out 380.7; flow across the line 1.79996e-4 against 1.8e-4 in.
- Window: `tour.tsx` (the note card, Back/Next through the views, × and Help › Tutorial Notes); Help › Guide, Tutorial, Tutorial Notes; File page tiles; palette entries; help cards.
- Shell: `update::guide()` and the `guide` command (download, checksum, Downloads, open).
- Guide: `docs/guide/en.md` (13 chapters), 13 screenshots from `tests_ui/guide_shots.cjs`, `scripts/guide.cjs` (A4, cover, contents, page numbers), 23 pages, 4.2 MB; `release.yml` attaches it. The UI test harness moved to `tests_ui/harness.cjs` so both use it.
- 7 new UI checks (262 in all).

### 2026-12-26: Session 4 (0.2.0: flow in time)
- 0.1.15 released (run 50026716449, guide attached and its checksum confirmed).
- Solver: `Setup::inertia` (time derivative in the residual and Jacobian), `solve::prepare` shared by steady and time solves, `Run` holds an `Arc<Setup>` and can freeze its scale; `time.rs` (`march`, `Hooks`, `TimeRow`, `milne`, `ramp`).
- Model: `SolverSettings::time` (`TimeSettings`: on, end, step, adaptive, accuracy, ramp, max steps), checked in `set_solver` and `normalize`. Example `cavity-start`.
- Engine: `Job::run` marches when time is on (`Ran`, progress per iteration marked `inner`, per step with `time`), resume from a stop, summary `times` and `t`, kept in the file; the CLI prints one line per step; adaptive refinement refuses models in time.
- Window: Solver settings › Time; Solve › In Time and Time steps…; run line, badge, results tree and PDF report in time; monitors against time; help card and glossary.
- Verification: Couette start-up (order 2.05 with fixed steps, error 8.7e-5; adaptive 10⁻⁴ gives 5.3e-4 at the end), channel start-up through the model (centre speed 3e-5, flow 8e-5, wall friction 1.1e-4 relative), Taylor–Green decay (order 2.05 against a run with 8× smaller steps, L2 error 6.6e-5, all spatial). Larger Taylor–Green steps (0.2 to 0.05) gave orders 2.4 → 2.2: pre-asymptotic, so the measured steps are 0.05 to 0.0125.
- 9 new UI checks (272 in all). Real app: the cavity started from rest to 3 s, 39 steps, monitors against time.

### 2026-12-26: Session 4, continued (0.2.1: vortex shedding)
- 0.2.0 released (run 51900937524) after one failed run: the release-mode examples test counted time steps as continuation steps. Fixed the test; the full release-mode suite (`--include-ignored`) now runs locally before every release.
- Solver: chord Newton for time steps (`LinearSolver::again`, `SparseLu` keeps its last factors), per-step tolerance, `TimeSettings::max_step`.
- Post: `series::oscillation`. Engine: values group "Oscillation" (period, frequency, lowest, highest, mean per swinging monitor; Strouhal number from the lift first); unit kind "freq" (Hz).
- Example `cylinder-100`. Verification `cylinder_shedding` (tier 3, about 9 minutes): mesh 0.02 / 0.0025 at the cylinder, steps ≤ 0.005 s, to t = 7 s. Trials: coarse 34k unknowns: St 0.2977, cD 3.2168, cL 0.952; 66k: St 0.3007, cD 3.2266, cL 0.9826; steps halved: St 0.3015, cD 3.2270, cL 0.9840; 76k (cylinder 0.0015): 0.3007, 3.2265, 0.9824; 149k (finer wake): 0.3008, 3.2267, 0.9821.

### 2026-12-26: Session 4, continued (0.2.2: streamline stabilisation)
- Solver: `fe::laplacians`, `Setup::supg` (and `tau_fixed` for tests), SUPG terms in `assemble` for momentum and energy, residual and Jacobian; a finite-difference test of the whole Newton Jacobian (heat, buoyancy, time step, SUPG). Model: `SolverSettings::supg` (left out of the file while off). Check: warning on round models; advice on coarse fast flows.
- Found while comparing examples with SUPG on: the tutorial (water) would not converge: the test function carried an extra ρ (and ρ cp). Fixed, with a guard row. With SUPG the examples' key numbers move by at most 10⁻³ (cylinder lift 2%).
- Window: Solver settings › Stabilisation; help; guide text.

### 2026-12-26: Session 4, continued (0.2.3: animations)
- Model: `TimeSettings::frames` (default 50). Engine: `Frame`, frames gathered in `Job::run` by interpolation, kept across a carried-on march, `show_frame`/`shown_frame`, the last time saved and used to carry on whichever frame is shown, colour range over all frames. Shell: `show_frame`, `frames_target`, `save_frame`; bridge `show_frame`.
- Window: the player (`simui.tsx` Player: first, back, play/pause, next, last, slider, time, Save frames…); every results fetch keyed on the frame shown; Values says which moment; Time › Frames.
- 8 new UI checks. Real app: the shedding example, 40 frames, frame 11 at t = 1.1 s shows the wake before it swings.

### 2026-12-26: Session 4, continued (0.2.4: heating and cooling in time)
- Model: `TimeSettings::start_temperature`; monitors `Temperature { x, y }` and `HeatStored`; unit kind "energy" (J, BTU). Solver: `Setup::heat_from` (the heating ramp in `fix` and the fluxes). Post: `Values::heat_stored`, `series::rate`. Engine: stored heat per step (`Summary::stored`, in the file), Balances rows "Heat stored in the fluid" and "Rate the fluid stores heat". Window: Start temperature, the new monitors in the adder and Tables, the badge's balance with the stored heat.
- Example `heated-warming` (Ra 10⁵ from the cool wall's temperature, 21 s in release; Nu 4.5215 at the end).
- Verification: conduction from a wall heated at once (order 2.04, error 8.75e-5, wall heat flow 1e-3), the warming box (heat stored against heat in: 5.4e-4).
- Ended the 0.2.x batch here; next on the roadmap: 0.3.0 heat through solids.

### 2026-12-26: Session 4, continued (0.2.5: checks from the research, inflow in time)
- 0.2.4 released (run 51923393265). The user ran a deep-research pass on the reference values asked for; its summary is keyed into docs/REFERENCES.md (secondary). Version numbering switched to a plain sequence; roadmap renumbered.
- Params: `eval_at` takes t, `uses`. Setup: `from_model_at`. Engine: time-dependent inlets re-worked each step; scale from the strongest inflow. Time: `prepare_with` (idle cold start allowed), the starting state sets the scale.
- Verification: 2D-2 against the 2014 data (4 rows) and ΔP at t₀ + 1/(2f); 2D-3 (5 rows, steps ≤ 0.0025 s: drag 2.95103, lift 0.4705 converging with the step: 0.4654 at 0.005 s); convective layer (order 2.007, error 7.5e-6). Trials: the cylinder mesh at 0.0015 changed the 2D-3 lift by 0.0005; a trial at 0.00125 s steps stopped at the 5000-step limit.
- Christon et al. (2002) 8:1 cavity not attempted.

### 2026-12-26: Session 4, continued (0.2.6: heat through solids)
- 0.2.5 released (run 51944563314).
- Model: `Shape::solid`, `Solid`, `MATERIALS`, `Op::SetSolid`, `Model::interface`. Mesh: `Mesh::solid`, `with_solid`, `has_solid`, snapped outline points, layers refused with solids; files store the solid tags. Setup: `solids()` (materials per element, still nodes, `pfix`). Assembly: conduction-only branch for solid elements. Post: `heat_stored` per material, `solid_temperatures`. Engine: Values › Solids. Checks: heat alone may drive; no inlet/outlet on a solid edge; warning when heat is off.
- Window: Role › Solid with the material picker; solids drawn grey; interfaces plain grey; help; guide.
- Verification: composite wall exact (q to 1e-13, T to 2e-12 K); Kaminski & Prakash six Nu within 0.8 % (first run had Ra = Gr/0.7 instead of 0.7 Gr: all 12–23 % high, fixed); Quintero & Vera κ_w = 2 within 0.1 %, κ_w = 50 off by 0.2–1.3 % (not counted). The Δ_w = 10⁻³ exchanger ran out of memory at the mesh it needs.
- Example `conducting-wall` (Nu 3.4044 against 3.42 in the real app).

### 2026-12-26: Session 4, continued (0.2.7: heat-sink fins)
- 0.2.6 committed (8618286) and released.
- Values: wall heat flow at shared corners uses the element's own conductivity. Model: `interface` also covers solids in the fluid and solids side by side.
- Verification: straight fin against the exact 1D solutions (insulated tip and tip losing heat): base heat within 0.07 %, tip temperature within 0.002 K, efficiency tanh(mL)/mL within 0.07 % (Bi 1.25 × 10⁻⁴).
- Example `fin-in-air` (plate and fin in an air channel; Picard 8: Newton from the start wandered, 119 iterations against 14).

### 2026-12-27: Session 4, continued (0.2.8: heat-sink finishing)
- 0.2.7 released (run 51965588760). The user chose to finish the heat-sink work as its own 0.2.8, iterative solvers moving to 0.2.9.
- Values: `facing`, `solid_heat_to_fluid`, `solid_efficiency`; engine Values › Solids rows. Example `heatsink-row` (five fins; 30 W shared 5.43 base, 9.09, 3.52, 3.78, 3.91, 4.26 W). Heat-sink fin channel notes say its fin is ideal.
- Verification: layered-wall heat to fluid from A and C (exact, 2e-15); fin surface efficiency against tanh(mL)/mL (3.8e-5).
- Roadmap renumbered: 0.2.9 iterative solvers … 0.2.24 what went wrong.

### 2026-12-28: Session 4, continued (planning 3D with Datum Mesh)
- 0.2.8 released (run 52099676340).
- Read Datum Mesh 0.11.5 (branch claude/upbeat-maxwell-xxve2b): `solids/hexmesh/` (mapped and swept bricks from a `Topo`), `solids/tet.rs` (10-node tetrahedra, grids, prisms cut into tets, .msh/.inp readers), `solids/quality.rs`, `hexmesh/auto.rs`, the Gmsh service, benchmarks 49–50. The user chose to copy from it, credit "from Datum Mesh", allow Gmsh as a separate program; roadmap: 3D meshing 0.2.11, 3D flow 0.2.12, the rest one earlier.
- Wrote the research brief for the user to take to an outside research tool: A Quintero & Vera Table 2; B preconditioners and iteration counts; C parallel assembly and 2D-1 high-precision values; D Taylor–Hood stability in 3D and 3D benchmark values.

### 2026-12-28: Session 4, continued (0.2.9 work in progress: iterative solvers)
- Solver: `krylov.rs` (CSR, ILU(0), FGMRES), `amg.rs` (smoothed aggregation), `iterative.rs` (block preconditioner, `Iterative`, `Auto`); `LinearSolver::structure/pressure/report`; `assemble::mass_diagonal`, `pressure_operators`; `solve`/`march` tell the solver the blocks, hand it the pressure operators before each Jacobian, and put the solver and its iterations in the stats and the message. Model: `SolverSettings::linear`. Engine: `Auto` from the model; stored summary keeps the iterations. Window: Solver settings › Linear solver, help, run line and report name the solver and iterations; 3 new UI checks.
- Measured (release, cavity, iterations per system to 10⁻⁸): Re 100: 71, 77, 89 at 7 670, 30 404, 123 380 unknowns; Re 400: 212, 239, 375 (7 670, 30 404, 123 380: rising at the finest mesh, 256 s); Re 1000: Newton systems failed (fell back to direct). Cylinder 2D-1 (34 082 unknowns): 126, 14 s against 4.7 s direct, same answer to 2e-16. 123 380 unknowns: iterative 50 s, 0.75 GB peak; direct 20 s, 2.1 GB.
- Research brief (section B) received mid-session and applied: sign convention checked (unit test), consistent-mass diagonal for LSC, true-residual stopping, restart evaluated (20/50/100), AMG with |a_ij| strength and operator complexity recorded, AL deferred.
- Verification rows (`flow-verify/src/linear.rs`): quick: cavity Re 100 (coarse) and heated cavity Ra 10⁴ iterative against direct; full: cavity Re 100 (example mesh), cylinder 2D-1, iterations against mesh size at Re 100 and 400. `the_full_suite_passes` will fail until the report is regenerated (new rows).
- **TODO for the user:** Elman, Silvester & Wathen (2014), *Finite Elements and Fast Iterative Solvers*, 2nd ed.: its tables were not read by the research; if obtained, the boundary-adjusted LSC and PCD boundary conditions could be checked against it. Published iteration counts (Elman et al. 2006 Tables 5.1–5.4; Elman & Tuminaro 2009 Table 7.1) are context only, not rows: other elements (Q2–Q1), unrestarted GMRES, 10⁻⁶, exact block solves.

### 2026-12-28: Session 4, continued (0.2.9: iterative solvers)
- A sub-agent built the iterative path (krylov.rs, amg.rs, iterative.rs, linear.rs rows; commits 4bd29e5, a454681, a5d0d98); reviewed here. The user's research (0.2.9–0.2.12) keyed into REFERENCES; 2D-1 citations corrected; exchanger panel II rows added (0.47005 vs 0.4679, 0.85891 vs 0.8597); the κ_w = 50 gap remains (our values sit near the Δ_w = 10⁻³ row).
- For 3D (0.2.11–0.2.12) from the research: 27-node bricks (not Datum Mesh's 20-node) and the interior-vertex check on tetrahedra; 3D-1Z values from John (2002); the 3D cavity data are a 1 × 1 × 2 box (Guermond & Minev 2012).

### 2026-12-28: Session 4, continued (0.2.10 released: bigger models)
- A sub-agent built 0.2.10 from the research's section C (commits on this branch): `par.rs` (assembly by owners with an element-to-entry map, bit for bit the serial assembly; deterministic kernels; thread pools), the element kernel split out of `assemble.rs`, block-Jacobi ILU(0) after RCM ordering, GMRES without the preconditioned basis, u32 column indices, parallel Galerkin products, the old preconditioner freed first, Auto by the direct solver's estimated memory, `SolverSettings::threads` (CLI `--threads`, `--linear`; Solver settings › Threads; "Solved on N threads."), mesh limit 500 000 triangles, files to 256 MiB.
- Measured (release, 4 cores): assembly strategies (owners against colouring, Decisions); iterative 123 380 unknowns 51 / 30 / 26 s on 1 / 2 / 4 threads (0.2.9: 50 s on every core); the 0.2.9 iterative rows rerun: all pass, fewer iterations; 1 012 529 unknowns (cavity Re 100, through the engine as the app runs it) 223 s, 3.8 GB, 121 GMRES iterations per system (286 s and 4.5 GB before the u32 indices); file 38.4 MB, 0.10 s to write, 0.47 s to read; mesh 0.46 s; Values 0.05 s; the window's mesh 20.5 MB of JSON, a field about 5 MB.
- Verification rows (`flow-verify/src/parallel.rs`): quick: assembly bit for bit on the cylinder and the heated cavity, the cavity on 1 and 4 threads (iterative bit for bit, direct to 10⁻¹²); full: 2D-1 at about a million unknowns (974 544 unknowns, 248 s, 108 GMRES iterations per system; errors drag 2.7e-7, lift 3.2e-5, Δp 7.1e-5 against tolerances 1e-5, 1e-4, 2e-4, set after runs at 0.67 M and 0.97 M; the lift's 3e-5 does not fall with the mesh, cause unknown), the 1/2/4-thread table (bit for bit; 44 / 29 / 23 s). `the_full_suite_passes` fails until the report is regenerated (new rows).
- The real app (debug shell, Xvfb) opened the million-unknown cavity solved and stayed responsive (Decisions).
- Not done: AMG-preconditioned CG for the pressure Laplacian (not the bottleneck), an iterative stream function (10 s at a million unknowns), level-scheduled ILU (measured slower).
- Released as 0.2.10 (report regenerated, full release suite, UI checks, deny).

### 2026-12-28: Session 4, continued (0.2.11 released: 3D meshing, from Datum Mesh)
- A sub-agent built 0.2.11 on this branch (commits "0.2.11 (wip)"). Model: `Three`, `Sweep3`, `Axis`, `Elements3`, `Mesher3`, `Op::SetThree`, `Three::place/unplace`; example `duct-3d` (the 3D-1Z duct shape). Engine: `flow_mesh::three` (see Files), `Engine::mesh3/import_mesh/mesh3_view/msh/clear_mesh3/forget`, shell commands `mesh3`, `mesh3_view`, `import_mesh`, `clear_mesh3`, export `msh`, option `gmsh`; `flow-cli mesh3`. Window: `view3d.tsx`, ribbon Geometry › 3D Shape and Mesh › 3D, the 3D shape's properties, the tree row, help cards `three`, `mesh3`, `mesh3quality`, `view3d`, Options › Gmsh.
- Copied from Datum Mesh (0.11.5, branch claude/upbeat-maxwell-xxve2b): `solids/hexmesh/` (geom, tfi, intervals, source, sweep, mod, corpus, tests), the quality measures of `solids/quality.rs`, the `.msh`/`.inp` readers and the tetrahedron's shape functions and 14-point rule of `solids/tet.rs`, the prism cutting of `solids/assembly.rs`. Not copied: its 20-node element (27 here), its Gmsh service (written anew, see Decisions), its three.js view (own canvas view).
- Measured: Datum Mesh's corpus (cube, block, L, quarter ring, cylinder, tube, ring, elbow, steps, plate with hole) all mesh in 27-node bricks, closed, volume within 10⁻⁴; cone, stack and triangular prism refused, saying why. The duct: 3 056 bricks, 27 982 nodes (87 915 unknowns of 3D flow), scaled Jacobian 0.66–1.0, volume 4.5 × 10⁻⁵ over the exact (the cylinder's quadratic circle), made in 0.7 s (debug). A quarter-turn revolve, layers of 45°, 22.5°, 11.25°: volume errors 7.78 × 10⁻⁴, 4.93 × 10⁻⁵, 3.09 × 10⁻⁶, order 4.00, the same for bricks and tetrahedra. The pipe expansion revolved a full turn falls back to tetrahedra (it touches the axis), volume within 4.9 × 10⁻⁵. Gmsh 5.0.0 (the Python wheel's program, unpacked in the session's scratch folder with libGLU installed, run through a wrapper script as a separate process; never part of the repository) meshed the duct in 6 792 tetrahedra, 552 split for an inner vertex, closed and outward.
- Verification (`meshing3::quick`, in the quick set): 53 rows, all pass. `the_full_suite_passes` and the shipped record need the report regenerated (new rows), left to the release.
- 24 new UI checks (325 in all, all pass). Real app (debug shell, Xvfb, `tests_ui/realapp.sh` with the duct example opened at start): Mesh › 3D Mesh made the 3 056 bricks in 0.7 s and the 3D view drew them, coloured by boundary with the legend (Left · Inlet, Right · Outlet, Cylinder, the caps); dragging turned the view. No WebGL needed.
- Not done: the 3D mesh in the file; bricks for several shapes, solid parts or regions touching a revolve's axis; local sizes in 3D; a better cure than the centre split for tetrahedra with no inner vertex; the discrete inf–sup diagnostic (needs 0.2.12's assembly).

- Released as 0.2.11: version first, then the report (231 of 231 pass, compared with 0.2.10), the full release suite, clippy, UI checks, guide, deny. (0.2.10 too: its first report run was built before the version bump and labelled 0.2.9, so it was discarded and run again; bump the version before the report.)
## 5. Known limits

- 3D (0.2.11): meshes only, no 3D solve (0.2.12). The 3D mesh is not saved in the .dflow file. Bricks only for one fluid shape (with holes) that maps or sweeps and is clear of a revolve's axis; other regions get tetrahedra. Tetrahedra split for an inner vertex can be slivers. Gmsh is checked only where it is installed (not in CI). Imported meshes: one kind of element per file; no prisms or pyramids.

- In time (0.2.0–0.2.4): the accuracy is per step, so the error at the end is a few times it; boundary values do not change in time (only the ramp); adaptive refinement is for steady flow; frames are not saved in the file; reference values from the research summary (2D-2, 2D-3 and later) are secondary until checked against the originals.

- Particle paths are for steady flow only (they are also streamlines). A particle that reaches a periodic edge ends there instead of re-entering at its partner. The flow across a line inside the fluid matches the flow in only to the discretization (Taylor–Hood conserves mass weakly), about 10⁻⁵ on the examples.

- Axisymmetric models have no swirl (flow round the axis) yet; a developed (parabolic) inlet that does not touch the axis (an annulus) uses the plane two-wall parabola, not the annulus profile.

- With a non-Newtonian fluid or a viscosity that follows temperature, the force on a wall at a corner it shares with another boundary uses the fluid's base viscosity there (forces elsewhere come from the equations' own balance and are exact).

- Flows driven only by pressure (periodic sections, pressure inlets) have no inlet speed before solving, so the Reynolds number and the turbulence warning are not worked out for them (shown as —).

- 2D, steady, laminar only. No turbulence model: the setup check refuses flows that are probably turbulent.
- Symmetry and slip edges must be straight and horizontal or vertical.
- The direct solver's memory grows faster than the mesh: about 200 000 unknowns is the practical size in 0.1. From 0.2.9 the iterative solver takes larger models with about a third of the memory, but it is slower where the direct solver fits, its iterations rise with the Reynolds number, and at Re 1000 its Newton systems did not converge (the direct solver took them where it could). From 0.2.10 a million unknowns solve iteratively in under 4 minutes and 3.8 GB on 4 cores (cavity Re 100); its iterations still rise with the mesh (about 78 per system at 120 000 unknowns, 120 at a million).
- On several threads the iterative solver gains less than the assembly: its smoothing and products are limited by memory bandwidth (cavity, 120 000 unknowns: 51 s on 1 thread, 26 s on 4). The direct solver gains nothing from more threads here.
- The stream function (streamlines) at a million unknowns takes about 10 s (a direct solve of its own).
- No stabilisation for strongly convection-dominated flow on coarse meshes (SUPG comes in 0.2): the check warns when the mesh is coarse for the speed.
- Drawing speed of contours above about 8 000 elements has not been timed.
- A single block taller than a page (a very long note) is not split; tables are.
- No guide PDF and no Help › Tutorial yet; one document at a time.
- The cylinder benchmark's reference values and Kovasznay's solution are still from secondary sources (see `docs/VERIFICATION.md`); the other benchmarks were checked against their original papers in 0.1.3.
- The installer and the app run on Windows (the user confirmed 0.1.1 on their computer). Saving straight to PDF and installing an update from inside the app have not been reported on yet.
