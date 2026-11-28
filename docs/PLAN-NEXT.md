# Datum Flow: what next (after 0.1.5)

Written 2026-11-28 at the user's request: before building more, look at what Datum Mesh has added since Flow copied from it, compare Flow with the CFD tools engineers use worldwide (commercial and open source), and plan the next releases. The comparison itself, with product names, was given to the user in the chat; this file keeps only what follows from it (FAMILY §13: no product names in the repository). Guide and tutorial wait until the app is further along (the user, 2026-11-28).

## Where Flow stands (0.1.5)

- 2D, steady, laminar flow with heat and natural convection; Taylor–Hood elements, Newton, direct solver.
- Drawing (rectangles, circles, polygons, arcs, rounded corners, DXF), fluids with sources, boundaries with a setup check, automatic mesh with refinement, results (contours, streamlines, arrows, probes, line plots, values), files that open solved, PDF report, command line.
- A verification report in every release: 48 checks, the cavity, heated cavity and step checked against the original papers.

## What the tools used worldwide have that Flow lacks

Grouped by how much each matters to the engineers Flow is for (2D sizing, process and HVAC checks, teaching), not by how impressive it is.

| Area | What the established tools offer | Flow today |
| --- | --- | --- |
| Geometry | Parametric sketching with dimensions and constraints; CAD import; parameters that drive the drawing | Shapes typed or drawn, no constraints or parameters |
| Boundary conditions | Flow-rate and pressure inlets, profiles from formulas or tables, walls with a heat-transfer coefficient, periodic and sloping symmetry edges | Velocity inlet (uniform or parabolic), pressure outlet, walls, axis-aligned symmetry |
| Fluids | Libraries with temperature-dependent properties; non-Newtonian fluids (power law, Carreau) | Constant properties at one temperature |
| Geometry types | Axisymmetric models (pipes, nozzles, valves) | Plane 2D only |
| Meshing | Boundary-layer (inflation) layers; adaptive refinement from an error estimate | Size field with refinement at walls, corners, wakes |
| Studies | Parameter sweeps and optimisation, with tables and charts of the results | One case at a time |
| Physics | Time-dependent flow, turbulence models, heat through solids, multiphase, species | Steady laminar, fluid only |
| Results | Formulas over fields, integrals across any line, particle paths from a seed line, animations | Fixed fields, values on boundaries, probes and lines |
| Automation | Scripts and journals, batch runs, clusters and GPUs | `flow-cli`, one machine, threads |
| Scale | 3D, millions of cells | 2D, about 200 000 unknowns |

## Where Flow is already ahead, and must stay ahead

- **Proof in the app.** Every release carries its verification record (exact solutions, orders of accuracy, benchmarks within a Grid Convergence Index band, validation, regression), shown in Help › Verification. The established tools publish such material separately, if at all.
- **Plain-language checks before solving**, and advice when a solve fails.
- **Free, offline, small, MIT**; files on the user's computer; no licence server or account.
- **Files that open solved**, exactly.
- **One family**: Datum Calc for hand checks, Mesh for solids, Plot for graphs.

## From Datum Mesh (0.10.0 to 0.10.14) that Flow should take

| From Mesh | Use in Flow | Size |
| --- | --- | --- |
| The sketcher (dimensions drawn and changed in place, constraints with icons, sizes typed while drawing, the sketch panel, drag within constraints, box select, right-click menus) | Draw the flow region with dimensions and parameters; boundaries follow edges by name when the sketch changes | Large: Mesh's sketcher runs on a geometry engine of about 31 000 lines (MIT or Apache-2.0) that Flow would copy in |
| Parameters and expressions (`W / 2`) | Sizes, speeds and temperatures as parameters; the base for sweeps | Medium |
| "Needs repair" items when geometry changes | A boundary whose edge is gone is kept, named, and the solve says why it waits | Small |
| Status badges in words (model, solve, balance) and a model-check panel | Above the view: the model's state, the solve's, mass and heat balance | Small |
| Tables in the bottom panel, typed into in place, paste from a sheet | Boundaries, probes, plot lines and monitors as tables | Medium |
| A results tree with each result's largest value | Results tab of the tree | Small |
| Hint cards that close for good; examples in folders with a search | Same | Small |
| Mode residuals reported, nothing returned quietly | Already Flow's rule for the solver; keep it for every new solve | — |

## Proposed releases

Depth in 2D first, then time. Each release has its verification rows; any FAIL blocks it.

| Version | What | Verification added |
| --- | --- | --- |
| 0.1.6 | **From Mesh, the window**: status badges, model-check panel, results tree with largest values, tables (boundaries, probes, lines, monitors) typed in place with paste, hints that close, examples in folders | — (no new physics) |
| 0.1.7 | **The sketcher** from Mesh with dimensions and constraints; boundaries follow edges by name; "needs repair" | Geometry tests: a dimension change keeps every boundary |
| 0.1.8 | **Parameters** (sizes, speeds, temperatures, fluid) and **sweeps** with a table and chart of the chosen values | Channel pressure drop against speed matches 12 μ U L / H² at every point of a sweep |
| 0.1.9 | **More boundaries**: flow-rate inlet, pressure inlet, profile by formula or table, convective walls (h, T∞), sloping symmetry and slip walls, periodic edges | Exact: a periodic channel; a convective wall in conduction; slip on a sloping edge |
| 0.1.10 | **Fluids**: temperature-dependent properties, non-Newtonian (power law, Carreau) | Exact: power-law channel flow; a published power-law cavity |
| 0.1.11 | **Axisymmetric** flow: pipes, nozzles, sudden expansions | Exact: Hagen–Poiseuille; published Nusselt numbers for pipe flow |
| 0.1.12 | **Adaptive mesh refinement** from an error estimate (refine until a chosen value stops changing) and **boundary-layer layers** | The cylinder's drag to the published value with fewer elements than now |
| 0.1.13 | **Results**: formulas over fields, flow across any line, particle paths from a seed line | Flow across a line equals the inlet flow |
| 0.1.14 | Guide and tutorial (Help › Guide, Help › Tutorial) | — |
| 0.2.x | Time-dependent flow, vortex shedding, animations, transient heat (as already planned) | Cylinder at Re 100: the published drag, lift and Strouhal number |

Later releases (0.3 and on) stay as in the roadmap: heat through solids, bigger models, 3D, optional external solvers, turbulence, CAD and family links, teaching.

## Decisions for the user

1. **The sketcher**: copy Mesh's geometry engine into Flow (one sketcher across the family, proven by the user's own review in Mesh; a larger build) or write a smaller sketcher for Flow alone. Recommended: copy Mesh's.
2. **Order**: 2D depth (0.1.6 to 0.1.13) before time-dependent flow (0.2). Recommended: yes; most of Flow's users work steady 2D and axisymmetric cases.
3. **Scripting**: FAMILY §2 keeps Python out of the apps (Plot alone has it). Recommended: parameters, sweeps and `flow-cli` instead.

## Papers still needed

Now:
- Schäfer & Turek (1996), the whole paper (pages 547–566): the cylinder benchmark's definitions and results (only 547–548 were supplied). It also defines the time-dependent cases for 0.2.
- Kovasznay (1948), *Proc. Cambridge Phil. Soc.* 44(1), 58–62.
- Celik, Ghia, Roache, Freitas, Coleman, Raad (2008), *J. Fluids Eng.* 130(7), 078001: the Grid Convergence Index procedure the report uses.

For the releases above:
- Shah & London (1978), *Laminar Flow Forced Convection in Ducts* (Academic Press): the chapters on parallel plates and circular pipes (Nusselt numbers, entrance lengths) for 0.1.9 and 0.1.11.
- A published power-law lid-driven cavity benchmark for 0.1.10, e.g. Neofytou (2005), *Advances in Engineering Software* 36, 664–680.
- John (2004), "Reference values for drag and lift of a two-dimensional time-dependent flow around a cylinder", *Int. J. Numer. Meth. Fluids* 44, 777–788, for 0.2.
- Optional: Salari & Knupp (2000), Sandia report SAND2000-1444 (the method of manufactured solutions, cited by the report).
