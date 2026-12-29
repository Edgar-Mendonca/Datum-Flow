# Datum Flow Guide

## Welcome

Datum Flow works out how a fluid flows, and how it carries heat, in a flat (2D) or round (axisymmetric) region. You draw the region, choose the fluid, say what happens at each edge, and Datum Flow meshes it, solves the steady laminar flow, and shows the speeds, pressures, temperatures and the numbers engineers need: flow rates, pressure drops, drag and lift, and heat flows.

This guide takes you through Datum Flow step by step, from installing it to a checked result. You do not need to read it in one go: each chapter stands on its own.

How to read this guide:

- Names in **bold** are buttons, tabs and boxes exactly as they appear in Datum Flow.
- An arrow › is a path: **Results › Line Plot** means the **Results** tab, then the **Line Plot** button.
- Keys are shown like this: [[Ctrl+S]].
- The orange numbers on the pictures match the numbered lists under them.

> **Tip.** Almost every group of tools in Datum Flow has a small **?** beside its name. Click it for a short card that says what the tools do and how to use them.

What Datum Flow solves:

- Steady, laminar, incompressible flow of a Newtonian fluid, or of a fluid that thins or thickens as it is sheared (power law or Carreau).
- Heat carried by the flow and conducted through it, with natural convection (warm fluid rising) when you want it.
- Flat regions, and round bodies with flow along their axis (pipes, nozzles, sudden expansions).

It does not solve a fluid with a free surface. Turbulent flow is solved, steady, with the Spalart–Allmaras turbulence model (Physics › Turbulence); without it, when the numbers say the flow is probably turbulent, Datum Flow says so before solving.

## Install, update and start

### Install

1. Download `DatumFlow-x.y.z-setup.exe` from the Releases page: github.com/Edgar-Mendonca/Datum-Flow/releases.
2. Run it. It installs for your own Windows account, so you do not need administrator rights.
3. The first time, Windows may show **Windows protected your PC**, because the installer is not code-signed yet. Click **More info**, then **Run anyway**.

The same page has `SHA256SUMS.txt`, with the checksum of every file, and this guide as a PDF.

### Updates

Datum Flow checks for a new version when it starts. When one is ready, the File page says so; click **Update now**. The download is checked against its published checksum before it installs, and Datum Flow restarts by itself. Your models are not touched.

### The File page

![The File page, where Datum Flow starts.](img/file.png)

1. **New.** A blank model, and the templates: a channel, a cavity, a step, a cylinder in a channel and a heated box, each with its boundaries set.
2. **The tutorial and the guide.** **Tutorial (guided example)** opens the model this guide uses; **Guide** downloads this guide.
3. **Examples.** Finished cases in folders (Flow in channels, Closed boxes, Heat). Type in the search box to find one by any word.
4. **About and updates.** The version, whether it is the latest, and the release notes.

The left side has **Open**, **Save**, **Save As**, **Print**, **Options** and **Roadmap**; the arrow at the top goes back to the model.

### The tutorial: learn by looking

![The tutorial example, with its note at the bottom right.](img/tutorial.png)

**Help › Tutorial** (or the **Tutorial (guided example)** tile) opens a warm rod in a slow water channel. It uses every view of Datum Flow, and each view has a note at the bottom right saying how it was filled in.

1. **The note** changes with the view. **Next** and **Back** go through the views in the sidebar's order: Geometry, Physics, Mesh, Solve, Results, Values, Plots, Sweep, Checks and Verification.
2. **×** hides the notes; **Help › Tutorial Notes** shows them again.

The tutorial is a model like any other: change anything you like, and save it if you want to keep it. The rest of this guide uses it for its pictures.

## The window

![The parts of the window.](img/window.png)

1. **The ribbon.** The tabs follow the order a simulation is built in: **Home**, **Geometry**, **Physics**, **Mesh**, **Solve**, **Results**, **Check**, **View** and **Help**.
2. **The sidebar.** The views: **Setup**, then Geometry, Physics and Mesh, then Solve and Results, then the pages of numbers: Values, Plots, Sweep, Checks and Verify.
3. **The model tree.** Everything in the model: Geometry, Fluid, Boundaries, Mesh, Solver, and, after a solve, the Results tab with each field's range.
4. **The view.** The drawing, the mesh and the results. The wheel zooms at the pointer; drag with the middle or right button (or hold [[Space]]) to pan; [[F]] fits the whole model.
5. **Properties.** The values of what is selected. Changes apply as you type them; [[Ctrl+Z]] takes them back.
6. **The status badges.** **Model** (does the setup check find anything that stops a solve), **Solve** (not solved, converged, stopped or not converged) and **Balance** (after a solve, how well mass and heat balance). None of them says the answer is right: that is for you to judge.
7. **The bottom panel.** Residuals and Monitors while solving, Checks, Tables to type into, and Messages.
8. **The status bar.** The units (click to switch), the Reynolds, Rayleigh and Prandtl numbers, the fluid, the values under the pointer after a solve, its position, and the zoom.

> **Tip.** [[Ctrl+K]] (**Tell me what you want to do**) finds any command by name. [[F1]] lists the shortcuts.

### Setup, step by step

**Setup** in the sidebar opens a panel on the right that walks through a new model: name and units, geometry, fluid, heat, boundaries, mesh, then check and solve. Each step says what it is for and ticks itself when it is done. It opens by itself for a new blank model; skip any step, since everything can also be set in the ribbon and on the right.

### Units

Each model has its units: **SI** (m, m/s, Pa, °C) or **US** (ft, ft/s, psi, °F), on the Home tab. Switching converts every number shown; the model itself does not change. Files always store SI base units.

## Draw the geometry

![The tutorial's geometry: a channel with a rod in it.](img/geometry.png)

The flow region is drawn from shapes. Shapes that **add** make the region; shapes that **subtract** cut bodies and holes out of it.

1. **Draw.** **Rectangle** and **Circle**: press, drag, release. **Polygon**: click each corner; [[Enter]] or a double-click closes it, [[Esc]] cancels. Pick **Add** or **Subtract** before drawing, or switch a shape later on the right.
2. **The shapes** are listed under Geometry in the tree. In the tutorial the Channel adds and the Rod subtracts.
3. **Exact sizes.** After drawing, type the position and size on the right. A side becomes an arc when you give it a bulge: 1 is a half circle, 0.414 a quarter. **Round Corner** rounds a corner with a radius you type.
4. **Edge names.** Click an edge and name it (Inlet, Outlet, Rod…). The names show in the view and in every list, so boundaries can be found by name.

With **Snap to grid** on, points land on grid points; hold [[Alt]] to place one freely. The grid step is set on the right.

### Solid parts

A shape's **Role** can be **Solid**: a part heat conducts through and nothing flows in, such as a wall, a fin or a heater. Pick its **Material** (copper, aluminium, steels, glass, concrete, nylon) or type your own conductivity, density and specific heat, and turn heat on in **Physics**. The solid is meshed with the fluid, and the temperature and heat flow carry on across their interface; edges between fluid and solid need no boundary and are drawn as plain grey lines. A solid's outer edges are walls to the flow; give them a temperature, a heat flux, heat to the outside, or leave them insulated. **Values › Solids** lists each solid's lowest, highest and mean temperature, the heat it gives the fluid across their interface, and its **surface efficiency**: how close its surface stays to its hottest point, (mean surface − reference) ÷ (farthest − reference) temperature, which is a fin's efficiency when the heat-transfer coefficient is even. The example **Cavity with a conducting wall** shows a box of air heated through a solid wall, **Aluminium fin in an air stream** a heated plate with a fin standing up into a channel of air, and **Heat sink with five fins** a row of fins across the flow, each giving a different share of the heat; a solid part may stand inside the fluid or against another solid.

### Templates and DXF

**Geometry › Templates** start from a ready-made drawing with its boundaries set. **Geometry › Import DXF** brings in closed loops of lines and arcs from a DXF drawing as shapes.

### The sketcher

**Geometry › Sketch** draws the region with lines, arcs and circles held by dimensions and constraints. Change a dimension and the region follows; each boundary stays on its edges.

- Draw with **Line**, **Rectangle**, **Circle** and **Arc**. Points snap to other points and to the grid; lines drawn level or upright stay so.
- **Dimension**: click a line (its length), a circle (its diameter), an arc (its radius) or two points (their distance), and type the size.
- Select items ([[Shift]] adds more) and pick a constraint: **Parallel**, **Perpendicular**, **Equal**, **Tangent**, **Coincident** and others. The status says **Fully defined** when nothing can move any more.
- **Finish** ([[Enter]]) makes the closed regions the flow region, in one step that [[Ctrl+Z]] undoes; **Cancel** leaves the model as it was.

## Physics: fluid, heat and boundaries

### The fluid

![The tutorial's physics: water at 20 °C, heat on, and the boundaries.](img/physics.png)

1. **Fluid.** Pick **Water**, **Air** or **Light oil** and the temperature: the density, viscosity, conductivity, specific heat and expansion coefficient are read from tables, and the source is shown. **Custom** lets you type every value. Properties stay constant during a solve, so choose a temperature in the middle of the range you expect.
2. **Heat** solves the temperature too. **Buoyancy** makes warm fluid rise (natural convection); it needs gravity and a reference temperature.
3. **The flow numbers.** The Reynolds number (and with buoyancy the Rayleigh number) say what kind of flow this is. They are worked out from the fluid, the fastest inlet or moving wall, and a reference length; set the length under Physics when the automatic one is not the one your case is known by.

**Viscosity** can also follow a **power law** (μ = K γ̇ⁿ⁻¹, for fluids that thin or thicken when sheared) or the **Carreau** model, and with Heat on a built-in fluid's viscosity can follow the local temperature.

**Shape of the model › Axisymmetric** solves a round body with flow along its axis on half of one section: the x-axis is the axis and y the radius. Draw only the half above the axis, and make the edge on the axis a **Symmetry** boundary.

### Boundaries

Every edge needs a boundary. Edges without one are drawn dashed in red.

4. **Add a boundary** with **Physics › Inlet**, **Outlet**, **Pressure Inlet**, **Wall** or **Symmetry**, then click its edges in the view. **Wall the Rest** puts every edge still free on a fixed wall.
5. **Its values** are on the right.

| Kind | What it sets |
|---|---|
| Inlet | The mean speed (or a flow rate), uniform or fully developed (a parabola between two walls). The speed can also come from a formula in s (0 to 1 along the edge), x, y, the time t (when solving in time) and the parameters, or from a table pasted from a sheet. |
| Outlet | The pressure there, usually 0: pressures are relative to it. |
| Pressure Inlet | Flow comes in, driven by a pressure held on the edge. |
| Wall | The fluid sticks to it. A moving wall has its own velocity (the lid of a cavity). |
| Symmetry | No flow across, free to slide along: a symmetry line or a slip wall, at any slope. |
| Periodic | A pair of edges: the flow leaving one comes back through the other, the pressure lower by the drop you give. |

With Heat on, each boundary also has its heat: a temperature, a heat flux, **To the outside** (heat leaves at h × (T − T∞)), or insulated.

## Mesh

![The tutorial's mesh, finer at the walls, in the wake and on the rod.](img/mesh.png)

The mesh divides the region into small triangles; the solution is worked out on them. Smaller triangles give a more accurate answer and take longer.

1. **Generate** builds the mesh and reports its quality.
2. **Size & Refinement.** **Size** is the general triangle size (**Auto** picks a sensible one). **Walls**, **Corners** and **Wake** make it finer where the flow changes fastest, as a share of the general size. **Local sizes** set the size on one edge, near a point or in a box.
3. **Quality** colours every triangle green, amber or red by its smallest angle (above 30° good, 20° to 30° fair, below 20° poor) and lists the thinnest; **Show** zooms to one.

### Boundary layers

**Mesh › Boundary layers** stacks thin elements along every wall, each a little thicker than the one before: how many, the first layer's thickness and how much each grows. Datum Flow's quadratic elements resolve laminar boundary layers well without them; they pay off on coarse meshes at high Reynolds numbers.

### Adaptive refinement

**Mesh › Adaptive refinement** refines the mesh where the estimated error is largest, solves again, and repeats until the value you watch stops changing. Add a monitor for the value that matters (a drag, a pressure drop, a heat flow) first. Each cycle estimates the error of every element from the jump in the velocity's gradient across its edges (Kelly et al. 1983) and halves the elements holding half of it. The sizes found are kept with the model; **Clear the refinement** goes back to the plain mesh.

> **Tip.** Solve on two mesh sizes: if the numbers you care about barely change, the mesh is fine enough.

## Solve

![The tutorial solved: the residuals fall, the monitors settle.](img/solve.png)

1. **Solve** starts. It repeats until the equations are satisfied: first simple, robust (Picard) steps, then fast (Newton) steps. **Stop** ends it at once and keeps the last state; **Resume** carries on from there.
2. **Residuals** plots how far the equations are from being satisfied, falling as the solve goes.
3. **Monitors** plots the values you watch (a drag, a heat flow, an outlet temperature) as they settle. Add them under **Tables › Monitors**.

**Solve › Solver Settings** sets the most iterations, the tolerance, the number of Picard steps, **Continuation** (raise the speed or heating step by step from an easy case, for hard flows), **Grad-div** (a stabilisation that helps strong natural convection) and **Stabilisation › Streamline (SUPG)**. SUPG is for fast flows and sharp temperature fronts on meshes too coarse for the plain method, which then shows wiggles. It adds a little smoothing along the flow, worked out from how far each element is from satisfying the equations, so an exact solution stays exact. It is for plane models only.

The **Solve** badge then says **Converged**, **Stopped** or **Did not converge**, and the **Balance** badge how well mass and heat balance.

### Solving in time

By default Datum Flow solves the **steady** flow: the flow that no longer changes. **Solve › In Time** follows the flow instead from rest at t = 0 to an end time. Use it for a start-up, or for a flow that never settles.

- **Solver Settings › Time** sets the **End time**. **Steps** are either **Chosen for accuracy** or **Fixed**.
- **Chosen for accuracy:** each step is as long as its estimated error allows. **Accuracy** is the error one step may make, as a share of the largest speed. The steps are very short at an abrupt start and grow as the flow settles.
- **Ramp** raises the inlets, pressures, moving walls and gravity smoothly from zero over that time, for a gentler start.
- **Longest step** caps the steps. A flow that may start to swing, such as vortices shed behind a body, needs it well under the period (say a twentieth): long steps damp the swinging before it can grow. 0 is a hundredth of the end time.
- **Heating and cooling.** With heat on, **Start temperature** sets the fluid's temperature at t = 0 (0 is the reference temperature). With a ramp, the walls' temperatures and heat fluxes rise from the start temperature. The **Heat stored** monitor follows the heat the fluid holds, and **Temperature at a point** (in **Tables › Monitors**) follows one place. **Values › Balances** checks that the heat conducted in equals the heat carried out plus the rate the fluid stores it. The example **Heated cavity warming up** shows a box warming from cold.
- **Play it back.** After a solve in time, a bar over the view plays the flow through time. It shows evenly spaced frames kept on the way (**Time › Frames**, 50 by default); the slider shows any one of them. Every field, value, probe, line and path then reads that moment, and the colour range stays the same through all the frames. **Save frames…** writes every frame as a numbered PNG with the time in its corner. Frames are kept while the model is open; the saved file keeps the last time.
- **Values › Oscillation** gives, for each monitor that settles into a swing, its period, frequency, lowest, highest and mean over the last full period, and the Strouhal number.
- While it runs, the Solve panel shows the time reached, the step and its size. **Monitors** plots each monitor against time.
- **Stop** keeps the last step; **Solve** again carries on from there. A run that reached its end time starts again from rest.
- The results are the flow at the last time reached. Forces include the fluid's inertia.

The steps follow the second-order backward difference formula (BDF2). The verification report checks it on flows started from rest whose history is known exactly, and on a decaying vortex. The example **Cavity started from rest** shows a lid starting at once and the eddy forming; **Vortex shedding behind a cylinder, Re 100** shows a vortex street forming behind the benchmark cylinder (it takes a few minutes).

## Results

![The tutorial's temperature, with particle paths and a line across the wake.](img/results.png)

1. **Colour by.** **Speed**, **Pressure**, **Temperature**, **Vorticity**, the stream function, and fields of your own (see below). **Colours…** picks the colour map and smooth shading or bands. Click the legend to set the range by hand, so several models can be compared in the same colours.
2. **On top.** **Streamlines**, **Arrows** and particle **Paths**.
3. **Measure.** **Probe** reads the values at points you click; **Line Plot** graphs a value along a line you draw; **Seed Line** starts particles; **Formula** makes a new field; **Values** opens the numbers.
4. **The Results tree** lists how the solve ended, each field's range, the monitors' final values, the probes and lines, and the mass and heat balance. Click a field to colour the view by it.

### Lines and the flow across them

A line plot also gives the flow across the line, counted from its left to its right as you walk from its first end to its second, and with Heat on the heat carried across and the mean temperature of the fluid crossing it. A line spanning the flow should carry the flow in: a quick check of mass conservation away from the boundaries.

### Particle paths

**Results › Seed Line**, then click the two ends of a line particles start from. Each path has a dot at every equal step of time, so dots far apart mean fast flow and close dots slow flow. The values table gives, for each seed line, how many particles leave and the shortest, mean and longest time they take: the time fluid spends in the region. A particle caught in an eddy goes round and comes back where it started; that is counted too.

### Fields from formulas

**Results › Formula** makes a new field from the solved ones, at every point: for example total pressure `p + 0.5*rho*speed^2`, or the tutorial's temperature rise `T - 293.15`. Use `x`, `y`, `u`, `v`, `speed`, `p`, `T`, `vort`, the fluid's `rho`, `mu`, `cp` and `k`, and the parameters, all in SI units. Choose how it is shown (a pressure, a speed, a plain number…) so the legend has the right unit.

## Values and plots

![The values the tutorial asks for.](img/values.png)

The **Values** page lists the numbers engineers need, in the model's units, in groups:

1. **Balances**: the flow in and the net flow through all boundaries (mass conservation); with Heat on, the heat conducted in and the heat carried out by the flow, which should match.
2. **Boundaries**: for each boundary, the flow through it, its mean pressure and temperature, the force on it in x and y (the drag and lift on a body) and the heat it puts into the fluid (with the Nusselt number on a wall held at a temperature).
3. **Monitors**: the final value of each monitor.
4. **Plot lines** and **Particle paths**: the flow across each line, and how long particles take to leave.

![The Plots page: the probe's values and the line across the wake.](img/plots.png)

The **Plots** page shows every probe's values in a table and a chart for every line, with the quantity to plot. **CSV** saves each.

> **Tip.** **Bottom panel › Tables** holds the boundaries, probes, lines and monitors as tables to type into, in the model's units. Paste probes and lines straight from a spreadsheet.

## Parameters and sweeps

Parameters are named values that drive the model: a speed **U** can set an inlet's speed, **T** a wall's temperature, **W** a sketch dimension. Change the parameter and every value it drives follows.

1. **Tables › Parameters › Add a parameter**: a name, a value and its kind.
2. **Drive a value**: pick what it sets and type an expression such as `U`, `2 * U` or `Re * mu / (rho * D)`. Expressions use + − × / ^, brackets, `pi`, `sqrt`, `abs`, `exp`, `ln`, `log10`, `sin`, `cos`, `tan`, `min` and `max`.

![The tutorial's sweep: the heat from the rod at three inlet speeds.](img/sweep.png)

**Solve › Sweep** runs the model over a list of values of one parameter and reads the monitors' final values as a table and a chart.

1. **The parameter** and its values, separated by commas, or a range such as `0.01 to 0.05 in 5`.
2. **Run the sweep.** Each value is meshed and solved on its own; the model itself is not changed.
3. **The table and the chart.** **CSV** saves the table, **PNG** the chart. A value that cannot be solved is listed with the reason, and the sweep carries on.

## Check the result

### Checks

![Checks: what must be right before a solve.](img/checks.png)

**Checks** lists what must be right before a solve: every edge has a boundary, the flow has a way out, temperatures are set only with Heat on, and the flow is laminar. Each finding has its level (**!** must be fixed, **⚠** worth a look, **✓** fine), what is wrong, and the fix; click it to select the boundary, edge or shape it is about.

### Judge the answer

A solve that converged is not yet a right answer. Before you trust a number:

- **Mass.** The net flow on the Values page, and the flow across lines spanning the region, should be close to zero and to the flow in.
- **Heat.** The heat carried out should match the heat put in.
- **The mesh.** Solve on a finer mesh (or let adaptive refinement do it) and see how much the number moves.
- **The flow regime.** A Reynolds number well above the laminar range means the real flow is probably turbulent: choose Physics › Turbulence › Spalart–Allmaras, and mesh the walls finely (Mesh › Boundary layers, the first nodes at y⁺ about 1).

### The verification report

![The verification report: every case with a known answer, computed against reference.](img/verification.png)

Every release of Datum Flow solves a set of cases with known answers (exact solutions and published benchmarks such as the lid-driven cavity and the flow past a cylinder) and shows the comparison: computed against reference, the error, the tolerance, and pass or fail. A release with any failure is not published. **Check › Verification Report** (or **Verify** in the sidebar) shows the report this version was tested with, and says for each reference value where it comes from.

## Report, print and export

- **Results › PDF Report**: a report of the model, its setup, the mesh, the convergence, the values and pictures of the results.
- **Print** ([[Ctrl+P]]): the view with a header and footer; choose the paper, orientation and margins, and codes such as `&[Model]`, `&[Date]` and `&[Page]`.
- **Picture (PNG)**: the view as it is.
- **CSV**: the probes and the line plots.
- **VTU**: every field, including your formulas, for a 3D viewer such as ParaView.

### The command line

The releases page also has `datum-flow-cli-x.y.z.exe`, which runs a model without the window:

| Command | What it does |
|---|---|
| `solve model.dflow` | Mesh, check and solve; print the residuals and the values. `--save`, `--vtu`, `--probes`, `--lines` and `--json` write the results. |
| `sweep model.dflow` | Run the model's sweep, or `--param U --values 0.1,0.2` for another. |
| `check model.dflow` | List what the setup check finds. |
| `mesh model.dflow` | Print the mesh quality report. |
| `example tutorial t.dflow` | Write a built-in example as a file. |
| `verify` | Print the verification record shipped with this version. |

## Files and shortcuts

A model is one `.dflow` file: the drawing, the fluid, the boundaries, the mesh and solver settings, and, once solved, the results, so it opens solved. It stays on your computer. A recovery copy is kept while you work (**File › Options**).

| Key | Does |
|---|---|
| [[Ctrl+N]] | New model (the File page) |
| [[Ctrl+O]] | Open |
| [[Ctrl+S]] | Save ([[Ctrl+Shift+S]] Save As) |
| [[Ctrl+P]] | Print |
| [[Ctrl+Z]] / [[Ctrl+Y]] | Undo / Redo |
| [[Ctrl+K]] | Tell me what you want to do |
| [[F1]] | Shortcuts |
| [[F]] | Fit the model in the view |
| [[Esc]] | Cancel the drawing, back to Select |
| [[Enter]] | Close the polygon being drawn |
| [[Del]] | Delete the selected shape or boundary |
| [[Alt]] | While drawing: do not snap to the grid |

**Help › Glossary** explains the simulation terms in plain words. **Help › Report an Issue** opens a new issue on GitHub.
