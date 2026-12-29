# Changelog

## 0.2.15 — 2026-12-29

Turbulence, first model: the Spalart–Allmaras model and the distance to the walls.

- **Turbulent flow.** Physics › Turbulence (or the Turbulence button on the Physics tab) chooses Laminar or Spalart–Allmaras, a one-equation turbulence model (Spalart & Allmaras 1992) for steady, fully turbulent flow along walls. One more quantity, ν̃, is carried with the flow; from it comes the eddy viscosity that turbulent mixing adds to the fluid's own. The negative-ν̃ form of Allmaras, Johnson & Spalart (2012) keeps the model sound when ν̃ dips below zero between iterations.
- **What comes in.** Inlets bring ν̃ at a multiple of the fluid's kinematic viscosity (3 by default; 3 to 5 is the usual choice), walls hold ν̃ = 0, outlets let it out. Older files open as laminar, unchanged.
- **The setup check.** With the model on, a fast flow is no longer refused as "probably turbulent". The check still says when the model does not fit: a flow slow enough to be laminar (a warning), wall cells too thick for it (it estimates y⁺ and suggests a first boundary layer thickness), and what the model cannot do yet (heat, flow in time, round and 3D models, solid parts, fluids whose viscosity changes, the outside solvers), each refused with its reason.
- **Solving.** The flow and the model are solved together by Newton's method, with pseudo-time steps that fade as it converges; the residuals chart shows the model's as Turbulence. Streamline stabilisation of the flow is left off with the model (its own equation is always stabilised).
- **Wall distance.** The model needs the distance to the nearest wall everywhere; Datum Flow measures it exactly to the walls as meshed (curved edges included), not by an approximate equation.
- **New fields.** Results › Field › Eddy viscosity, Spalart–Allmaras ν̃ and Wall distance; they are kept in the saved file with the results.
- **A new example.** Flow in channels › Turbulent channel flow: water between two plates at Re 10⁴ with boundary layers fine enough at the walls.
- **Verified.** The verification report compares fully developed turbulent channel flow with Dean's friction law (1978) and Reichardt's law of the wall (1951), checks the model's own inner layer, and checks the wall distance against exact distances. The references were keyed in from the formulas as they are widely quoted; the report says so.

## 0.2.14 — 2026-12-29

OpenFOAM as a third solver, run as a separate program you install.

- **Solve with OpenFOAM.** Solve › Solver › OpenFOAM (or Solver settings › Solved by) solves the model with OpenFOAM, a free, open-source flow solver you install yourself (openfoam.com or openfoam.org). Datum Flow never includes it: it writes an OpenFOAM case from the model, runs OpenFOAM's steady solver as its own program with a time limit, follows its residuals in the residual plot, and reads its answer back. Stop ends OpenFOAM; the answer it last wrote is then shown.
- **The same mesh.** OpenFOAM is given Datum Flow's own mesh as one layer of cells, as deep as the model: each six-node triangle cut into four straight triangles through its corner and midside nodes, each a prism. Every boundary becomes one patch; inlets and moving walls get Datum Flow's own speed, face by face, so any profile, formula, table or flow rate is given and the inflow is exactly Datum Flow's.
- **Back onto the nodes.** OpenFOAM keeps one value per cell: at each node of Datum Flow's mesh its value is a least-squares fit through the cells round it. Views, probes, lines and values then work on OpenFOAM's answer as on Datum Flow's own; forces and flows are worked out with Datum Flow's equations, and OpenFOAM's own wall forces (its forces function object, where it works) are listed beside them (Values › OpenFOAM's own forces).
- **What OpenFOAM is given.** Steady 2D laminar flow without heat: inlets, outlets at a pressure, fixed and moving walls, symmetry lines, the fluid's kinematic viscosity. Anything else (heat, flow in time, 3D, round bodies, solid parts, periodic boundaries, pressure inlets, fluids whose viscosity changes) is refused by the checks before solving, each with its reason.
- **Results marked as OpenFOAM's.** The Solve badge, the results, the Values page and the saved file say the results are OpenFOAM's, with its version.
- **Finding OpenFOAM.** File › Options › OpenFOAM takes its etc/bashrc, its folder, or the folder of its simpleFoam (on Windows, a Linux path is a bashrc inside WSL); empty looks in the `DATUM_OPENFOAM` variable, on the PATH, then in the usual install folders. Find shows the version found, or says plainly that it is not there and where to get it. File › Options › OpenFOAM's files keeps each run's case in a folder of yours.
- **Write OpenFOAM Case.** Solve › Write OpenFOAM Case… writes the case (constant/, system/, 0/) into a folder, to run OpenFOAM yourself. Solve › OpenFOAM Log… saves what OpenFOAM printed.
- **Compared.** Where OpenFOAM is installed, the verification report compares it with Datum Flow on the cylinder benchmark and the cavity at Re 1000, on the same mesh; elsewhere those rows are left out and the report says so.

## 0.2.13 — 2026-12-29

SU2 as a second solver, run as a separate program you install.

- **Solve with SU2.** Solve › Solver › SU2 (or Solver settings › Solved by) solves the model with SU2, a free, open-source flow solver you install yourself (su2code.github.io). Datum Flow never includes it: it writes SU2's input files from the model, runs SU2 as its own program with a time limit, follows its residuals in the residual plot as it prints them, and reads its answer back. Stop ends SU2; the answer it last wrote is then shown.
- **Node for node.** SU2 is given Datum Flow's own mesh: each six-node triangle as four straight triangles through its corner and midside nodes, so SU2's points are Datum Flow's nodes and its answer comes back without interpolation. Every boundary becomes one SU2 marker; inlets get the speed Datum Flow would hold at each node, so any profile, formula, table or flow rate is given exactly.
- **What SU2 is given.** Steady 2D laminar flow without heat: inlets, outlets at a pressure, fixed and moving walls, symmetry lines, the fluid's density and viscosity in SI units. Anything else (heat, flow in time, 3D, round bodies, solid parts, periodic boundaries, pressure inlets, fluids whose viscosity changes) is refused by the checks before solving, each with its reason.
- **Results marked as SU2's.** The Solve badge, the results tree, the Values page and the PDF report say the results are SU2's, with its version; the saved .dflow file says so too. Views, probes, lines and values work on SU2's answer as on Datum Flow's own. Forces and flows are worked out from SU2's velocities and pressures with Datum Flow's equations; SU2's own surface forces from its history are listed beside them (Values › SU2's own forces) as a cross-check.
- **Finding SU2.** File › Options › SU2 says where SU2_CFD is (empty: the `DATUM_SU2` variable, then the PATH); Find shows the version found, or says plainly that it is not there and where to get it. File › Options › SU2's files keeps each run's files in a folder of yours; otherwise they go in a temporary folder that is removed after the run.
- **Write SU2 Case.** Solve › Write SU2 Case… writes the case (mesh.su2, case.cfg, inlet.dat) into a folder, to run SU2 yourself. Solve › SU2 Log… saves what SU2 printed.
- **Datum Flow against SU2.** Where SU2 is installed, the verification compares the two on the same mesh: on the cylinder benchmark 2D-1 SU2's drag is within 0.02% of Datum Flow's (its own surface force within 0.7%), the pressure difference within 0.2% and the lift within 2%; on the cavity at Re 1000 SU2's main eddy is 6% weaker and its centre-line speeds up to 0.034 of the lid speed lower (SU2 8.3.0). These rows are left out, and the report says so, where SU2 is not installed, as in the release build.

## 0.2.12 — 2026-12-29

3D flow and the first 3D cases.

- **Solving in 3D.** A 3D model (extruded or revolved) is now solved in 3D: steady, incompressible flow of a fluid of constant viscosity, with Taylor–Hood elements on 27-node bricks (quadratic velocity, linear pressure on the corners) or 10-node tetrahedra, Picard then Newton as in 2D. Solve meshes the 3D shape first if there is no 3D mesh. Small models are solved directly; larger ones with the iterative solver, on every core, and the answer does not depend on how many.
- **Boundaries in 3D.** Each face swept from an edge of the drawing takes that edge's boundary. The two end caps are fixed walls unless you give them a boundary (the 3D shape's properties › End caps: any of the model's boundaries, or a new symmetry, outlet, inlet or moving wall). The surfaces of an imported mesh take the boundary with the same name. A new inlet profile, Developed in a duct, gives the flow developed across both directions of a rectangular duct.
- **Results in 3D.** After a 3D solve the 3D view colours its faces by speed, pressure or a velocity component, with a legend, and can show a plane cut through the flow at x, y or z = a value you move with a slider. The Values page lists every boundary's flow rate and mean pressure, the force, drag and lift on walls, the probes' pressure and speed (probes now have a z) and the pressure difference between the first two, and the mass balance.
- **The checks know 3D.** Heat, flow in time, solid parts, periodic boundaries and fluids whose viscosity changes are not solved in 3D yet: the checks say so plainly. Symmetry faces in 3D must face along x, y or z.
- **The 3D benchmark.** The duct example is now the 3D cylinder benchmark (3D-1Z of Schäfer & Turek 1996), ready to solve: its inflow developed in both directions, probes at the benchmark's two pressure points.
- **Verification.** New rows: a quadratic 3D flow and plane Poiseuille flow through the model, exact on bricks and tetrahedra; flow in a square duct against its series solution, converging at the elements' order; the discrete inf–sup constant of both element pairs on a sequence of meshes (no spurious pressure modes); the 3D assembly on four threads, bit for bit the serial one; mass conservation and the boundary conditions in 3D; the 3D cylinder 3D-1Z against John (2002) and within the 1996 intervals; the 1 × 1 × 2 lid-driven cavity at Re 1000 against Guermond & Minev (2012).
- **Not kept in the file.** 3D results, like the 3D mesh, are kept while the model is open: solve again after opening it.

## 0.2.11 — 2026-12-28

3D meshing, from Datum Mesh.

- **3D shapes from the drawing.** Geometry › Extrude pushes the drawing out of its plane by a depth; Geometry › Revolve turns it about a line of the drawing (along x or y) by an angle up to 360°. The 3D shape is part of the model and saved in the .dflow file; files from earlier versions open unchanged. Geometry › 2D Only goes back to the 2D model.
- **3D meshes for Taylor–Hood flow in 3D:**
  - 27-node bricks (quadratic velocity, the pressure on the 8 corners), from the mapped and swept brick mesher of Datum Mesh, now making all 27 nodes. It takes blocks, outlines with right-angled sides, discs, rings, plates with a round hole and revolved sections clear of the axis. New in Flow: a long channel with one round hole (a cylinder in a channel) is cut into a square block round the hole and plain blocks either side, so the bricks stay well shaped.
  - 10-node tetrahedra: the drawing's triangles swept into prisms, each cut into three. A tetrahedron with all four corners on the boundary is split at its centre, so every tetrahedron has a corner inside the region (the condition the stability theorem for these elements asks for).
  - Automatic chooses bricks where they can be made and well shaped, else tetrahedra, and says why.
  - The mid-edge, face and centre nodes lie on the true curves: on the circle of a revolve, on the arcs of the drawing.
  - Every boundary face knows the 2D edge it came from (or the end face it is on), so 0.2.12 can put inlets, walls and outlets on them.
- **The 3D mesh quality report:** scaled Jacobian, Jacobian ratio, aspect ratio, skew, smallest and largest angles; folded elements, whether the boundary is closed with every face outward, the volume against the exact one, and whether every tetrahedron has an inner corner.
- **The 3D view:** turn, pan and zoom; faces coloured by boundary or by quality; element edges on or off.
- **Gmsh as a separate program** for other shapes: install it yourself (it is never included), set where it is under File › Options › Gmsh, or put it on the PATH. Datum Flow writes its script, runs it and reads the mesh back. If it is not installed, the message says so.
- **Mesh files:** Mesh › Import Mesh reads .msh (Gmsh, ASCII, formats 2.2 and 4.1) and .inp files, in tetrahedra or bricks; linear ones are made quadratic. Mesh › Export .msh writes the 3D mesh with every boundary face named. The command line has `flow-cli mesh3`.
- **Solving stays 2D in this release.** A 3D model says plainly that solving in 3D comes in 0.2.12.
- **Checked.** New rows in the verification report: the volume of extruded shapes (exact) and revolved ones (the error falls at fourth order round the turn, measured 4.00); every element's Jacobian above zero; the boundary closed and outward, with ∮ n dA = 0 and ∮ x·n dA = 3V; the node counts of 27-node bricks and 10-node tetrahedra; no tetrahedron without an inner corner; a mesh written as .msh and read back the same.
- **Not yet:** the 3D mesh is not kept in the .dflow file (make it again after opening); bricks are not made for regions of several shapes, with solid parts, or touching a revolve's axis (tetrahedra are); Gmsh's meshes are checked by a test only where Gmsh is installed.

## 0.2.10 — 2026-12-28

Bigger models: assembly on every core, and meshes of a million unknowns.

- **The equations are built on every core.** Building the equations of each Newton step (the assembly) is shared over the computer's cores. On 4 cores it is about 20 times faster than in 0.2.9 at a million unknowns (4.1 s down to 0.19 s): partly the cores, partly a map, kept for the whole solve, of where each element's numbers go.
- **The same answer on any number of cores.** Each number is still added up by one core, in the same order as before. So the equations come out the same to the last digit on any number of cores, and the same as in 0.2.9.
- **The iterative solver is faster and uses less memory.**
  - Its multigrid now smooths in parts, one part per core.
  - Its products and sums run on every core.
  - The unknowns are numbered so that neighbours sit together in memory.
  - It no longer keeps a second set of vectors, and it frees the last step's work before starting the next.
  - It needs fewer iterations: the cavity at Re 400 on a fine mesh takes about half as many.
  - The cavity at 120 000 unknowns: 26 s and 0.47 GB on 4 cores (0.2.9: 50 s and 0.75 GB).
  - Its answer, too, is the same to the last digit on any number of cores.
- **A million unknowns.** The lid-driven cavity at a million unknowns solves in under 4 minutes and 3.8 GB on 4 cores. Meshes may now have 500 000 triangles (up from 200 000), and files with their results up to 256 MB. At a million unknowns the file is 38 MB, and it saves and opens in under a second.
- **Automatic choice by memory too.** Automatic still keeps the direct solver up to 300 000 unknowns, but only if its memory estimate fits in the memory free on this computer; otherwise it uses the iterative solver. The same goes when the direct solver steps in for a step the iterative solver could not solve. The direct solver's memory grows faster than the model (2.2 GB at 120 000 unknowns, 5.7 GB at 260 000), and running out of memory would have closed the app.
- **Solver settings › Threads:** how many cores to use; 0, the default, uses them all. The command line has `--threads` (and `--linear auto|direct|iterative`). The solve message says how many threads were used.
- **Checked.** New rows in the verification report:
  - The equations built on 4 cores equal the one-core equations in every digit: on the cylinder benchmark's mesh, and on the heated cavity.
  - The cavity solved on 1 and on 4 cores: the same answer to the last digit with the iterative solver, and to 10⁻¹² with the direct one.
  - The cylinder benchmark (2D-1) on a mesh of about a million unknowns, with the iterative solver: drag, lift and pressure difference against the high-precision values.
  - The times on 1, 2 and 4 cores are recorded, not judged.
- **Known limits.** More cores help the iterative solver less than the assembly: memory speed limits it (120 000 unknowns: 51 s on 1 core, 26 s on 4). The direct solver gains nothing from more cores. Streamlines at a million unknowns take about 10 s to work out.

## 0.2.9 — 2026-12-28

Iterative solvers, for models too big for the direct solver.

- **A new linear solver: iterative (GMRES).** Each Picard or Newton step solves one large set of linear equations. Until now that was always the direct solver, whose memory grows faster than the mesh (about 2 GB at 120 000 unknowns). The iterative solver needs about a third of that memory. It is Datum Flow's own code, written from the published methods:
  - flexible GMRES with restarts;
  - a block preconditioner for the coupled flow equations, with temperature as its own block;
  - multigrid for velocity and temperature;
  - pressure convection–diffusion for the pressure.
- **Solver settings › Linear solver:** Automatic, Direct or Iterative.
  - Automatic (the default) keeps the direct solver up to 300 000 unknowns, so every model you have solves exactly as before.
  - Above that, Automatic uses the iterative solver.
- **If the iterative solver does not converge on a step,** the direct solver takes that step when the model is small enough, and the solve message says so.
- **The Solve panel and the report name the linear solver used.** With the iterative one, they also give its iterations.
- **Checked.** New rows in the verification report:
  - The cavity, the heated cavity and the cylinder benchmark (2D-1), solved iteratively, give the direct solver's values to 10⁻¹³ or better.
  - A table of iterations against mesh size for the cavity at Re 100 and 400.
  - Two more exchanger rows, with the wall's ends held at the inlet temperatures (Quintero & Vera 2017, Table 2), within 1%.
- **A citation corrected.** The cylinder benchmark's ten-digit reference values (2D-1) are Nabh's (1998), as quoted by John & Matthies (2001). The report used to say they came from the benchmark authors' results pages. The numbers are unchanged.
- **Known limits.** Where the direct solver fits in memory, it is faster. The iterative solver's iterations stay nearly level as the mesh is refined, but they rise with the Reynolds number. At Re 1000 its Newton steps did not converge here: the direct solver took them.

## 0.2.8 — 2026-12-27

Finishing the heat-sink work.

- **Values › Solids gives two new numbers for each solid part:**
  - **Heat into the fluid:** the heat the part hands to the fluid across their interface. On a heat sink, the parts' shares add up to the heating.
  - **Surface efficiency:** how close the part's surface stays to its hottest (or coldest) point. It is worked out as (mean surface − reference) ÷ (farthest − reference) temperature. For a fin with an even heat-transfer coefficient, this is the fin efficiency.
- **New example: Heat sink with five fins.** It is a side view: a warm base with five aluminium fins across a channel of air. The first fin gives the most heat; the fins behind it sit in its wake.
- **The older Heat-sink fin channel example** now says plainly that its fin is held at one temperature, as an ideal fin. It is drawn from above, so the fin's base is out of the drawing.
- **Checked.** New rows in the verification report:
  - On the layered wall, the heat each solid gives the fluid is exact to round-off.
  - On the straight fin, the surface efficiency in Values matches tanh(mL)/(mL) to 4 × 10⁻⁵.
- **Roadmap.** Iterative solvers move to 0.2.9; everything after shifts by one.

## 0.2.7 — 2026-12-26

Heat-sink fins.

- **New example.** Aluminium fin in an air stream: a base plate heated from below, with a fin standing up into a channel of air. Heat conducts through the plate and up the fin, and the air carries it away.
- **Fins anywhere.** A solid part can now stand inside the fluid or sit against another solid part. The edges they share need no boundary, and they are drawn without a name.
- **More accurate heat flow at solid corners.** Where a solid's edge meets another boundary, the heat through the wall is now worked out with the solid's own conductivity. Before, the fluid's was used, which made the heat through a fin's base about 2.5% low.
- **Checked.** New rows in the verification report compare a straight fin with the exact one-dimensional fin solutions, with an insulated tip and with a tip losing heat:
  - heat through the base within 0.07%;
  - tip temperature within 0.002 K;
  - fin efficiency tanh(mL)/(mL) within 0.07%.

## 0.2.6 — 2026-12-26

Heat through solid parts.

- **Solid parts.** A shape's Role can now be Solid, with a material: copper, aluminium, carbon or stainless steel, glass, concrete, nylon, or your own conductivity, density and specific heat. Nothing flows in a solid part; heat conducts through it.
- **One mesh for fluid and solid.** The part is meshed together with the fluid around it, sharing nodes along their interface. Temperature and heat flow carry on across the interface, with no boundary needed there (the edge is drawn as a plain grey line).
- **Boundaries on a solid.** Its outer edges are walls to the flow and take any heat condition: a temperature, a flux, heat to the outside, or insulated. The checks refuse an inlet or outlet on a solid's edge.
- **Steady and in time.** In time, the solid stores heat with its own density and heat capacity, and the heat balance counts it. Solids also work in round (axisymmetric) models, but neither that nor solids in time has been checked against a known answer yet.
- **Values › Solids.** Each solid's lowest, highest and mean temperature.
- **Conduction alone.** A model with nothing flowing, heated through its walls, can now be solved; before, the checks refused it as "nothing drives the flow".
- **New example.** Cavity with a conducting wall (Kaminski & Prakash 1986).
- **Checked.** New rows in the verification report:
  - A wall of solid, still fluid and solid layers with convection on both sides is exact to round-off.
  - Kaminski & Prakash's cavity with a conducting wall: six Nusselt numbers (Gr 10⁵ and 10⁶, three wall conductivities), all within 0.8% of the paper.
  - Quintero & Vera's counterflow exchanger with a low-conductivity wall: outlet temperatures within 0.1% of the exact solution.
- **Not yet checked.** The same exchanger with a highly conducting wall comes out 0.2–1.3% higher than the paper's values. A finer mesh or a higher Péclet number does not change that, and the cause is not known yet, so the report lists it as not verified.
- **Good to know.**
  - Boundary layers cannot be combined with solid parts yet.
  - Points that two shapes share are now made exactly the same when meshing. This removes slivers where shapes touch, and can change a mesh slightly.

## 0.2.5 — 2026-12-26

Checks against newer reference values, and inflow that changes in time.

- **Inlets that change in time.** An inlet's speed formula can now use t, the time in seconds (0 when steady). For example, `6*s*(1-s)*sin(pi*t/8)` gives an inflow that rises and falls. Solving in time works such inlets out again at every step.
- **Cooling from a hot start.** A model in time may now be driven by its starting state alone, such as a warm fluid cooling with nothing else driving it. Before, the solver refused it as "nothing drives the flow".
- **Vortex shedding, Re 100: the peak lift is now checked.** The paper's 1996 interval for the largest lift (0.99 to 1.01) lies above the benchmark group's own later results (about 0.986). The report now compares the largest and lowest lift, the largest drag and the Strouhal number with the group's 2014 reference data, within 0.5%. That is how much their own published drag values differ.
- **Checked.** New rows in the verification report:
  - The 1996 pressure difference, half a period after the largest lift.
  - The time-dependent cylinder of John (2004), with an inflow that rises and falls over 8 s:
    - largest drag 2.95103 (reference 2.950922);
    - largest lift 0.4705 (reference 0.47795; it comes closer as the steps shrink);
    - the times of both;
    - the pressure difference at 8 s, −0.1120 (reference −0.1116).
  - A layer cooled through a surface (Biot number 2) follows its exact series. It is second order in time, with error 7.5 × 10⁻⁶.
- **References.** Every new value is listed in docs/REFERENCES.md with its source, table and equation. The values were keyed in from a research summary and are marked as secondary until checked against the originals.

## 0.2.4 — 2026-12-26

Heating and cooling in time.

- **Start temperature.** Time › Start temperature sets the fluid's temperature at t = 0 when heat is on. 0 keeps the reference temperature.
- **Heating ramp.** With a ramp, the walls' temperatures and heat fluxes rise smoothly from the start temperature, together with the inlets and gravity.
- **New monitors.** Heat stored in the fluid follows the heat the fluid holds above the reference temperature. Temperature at a point is in Tables › Monitors.
- **The heat balance in time.** Values › Balances adds the heat stored in the fluid and the rate it stores heat. The heat conducted in should equal the heat carried out plus that rate, and the Balance badge checks it.
- **New example.** Heated cavity warming up: the Ra 10⁵ box starts cold and the warm wall heats it. Its Nusselt number falls to the steady 4.52 as the roll forms.
- **Checked.** New rows in the verification report:
  - Conduction from a wall heated at once follows its exact series. Fixed steps are second order in time (2.04). The temperature error at t = 0.1 h²/α is 9 × 10⁻⁵, and the heat through the heated wall is right to 10⁻³.
  - A closed box warming with natural convection keeps its energy: the heat stored equals the heat that came in through the walls to 5 × 10⁻⁴.
- **Good to know.** The ramp's effect is tested, but there is no published case that checks its accuracy.

## 0.2.3 — 2026-12-26

Play the flow through time.

- **Frames.** While a model is solved in time, Datum Flow keeps evenly spaced frames, 50 by default (Time › Frames). Each frame is the flow at that moment, worked out from the steps either side of it.
- **The player.** After the solve, a bar over the view plays the frames one after another, steps through them, or shows any one from its slider. Every field, value, probe, plot line and particle path then reads that moment. The colour range stays the same through all the frames, so the colours mean the same throughout. The Values page says which moment it shows.
- **Save frames.** Save frames… writes every frame as a numbered PNG (Name-0001.png, Name-0002.png…), with the time in its corner, ready to make a film or a slide.
- **Monitors against time** (from 0.2.0) complete the picture.
- **Good to know.** Frames are kept while the model is open; the saved file keeps the last time, so files stay small. At a frame, particle paths are traced in that moment's flow as if it held still.

## 0.2.2 — 2026-12-26

Faster flows on coarser meshes.

- **Streamline stabilisation (SUPG).** Solver settings › Stabilisation › Streamline (SUPG). In fast flows and sharp temperature fronts on meshes too coarse for them, the plain method swings above and below the true answer. SUPG adds a little smoothing along the flow, sized from how far each element is from satisfying the equations. It applies to momentum and heat, in steady flow and in time.
- **Exact answers stay exact.** The added terms vanish where the equations hold. It is off by default, so existing models solve exactly as before. It is for plane models; on a round (axisymmetric) model it is left off and the check says so.
- **Advice.** When a solve on a coarse mesh does not converge, the advice now suggests the stabilisation.
- **Checked.** New rows in the verification report:
  - Heat carried by a flow at a Péclet number of 1000, with an exact answer, on a mesh fifty times too coarse for its outlet layer. With stabilisation the temperature overshoots by 0.028 (0.98 without). Five elements upstream of the layer the error is 0.0014 (1.19 without).
  - The answer is the same with water's density and heat capacity.
  - Poiseuille flow stays exact to round-off with stabilisation on.
  - Kovasznay flow keeps its orders of accuracy, 3.04 for velocity and 2.05 for pressure.
- **Good to know.** With quadratic elements, small swings remain in the last few elements before a layer thinner than an element, and they die away upstream.

## 0.2.1 — 2026-12-26

Vortex shedding.

- **New example: vortex shedding behind a cylinder, Re 100.** This is the benchmark cylinder of Schäfer & Turek (1996), case 2D-2, followed in time from rest. The wake starts to swing and vortices leave the cylinder from alternate sides, about three times a second. It takes a few minutes.
- **Oscillation values.** For a model solved in time, Values › Oscillation gives every monitor that has settled into a swing:
  - its period and frequency;
  - its lowest, highest and mean value over the last full period;
  - the Strouhal number (frequency × reference length / reference speed), taken from the lift when there is one.
- **Longest step.** A new time setting caps the steps chosen for accuracy. By default the cap is a hundredth of the end time. A flow that may start to swing needs a cap well under the period: long steps damp the swinging before it can grow.
- **Faster steps.** Each step reuses the factors of an earlier Jacobian while they keep converging, and factors afresh only when they do not. With steps chosen for accuracy, each step's equations are solved to a thousandth of the accuracy asked for. Together these make solving in time about three times faster.
- **Checked.** Case 2D-2 is in the verification report. The Strouhal number is 0.3007 and the largest drag coefficient 3.2266, both inside the paper's intervals (0.295 to 0.305, and 3.22 to 3.24).
- **Not yet checked.** The largest lift coefficient comes out 0.982 to 0.985. This value is settled: finer meshes and shorter steps no longer change it. The paper's interval is 0.99 to 1.01, keyed in from later work that quotes it. The report gives the value and lists it as not verified until the benchmark's later reference values can be checked.

## 0.2.0 — 2026-12-26

Flow in time.

- **Solve in time.** Solve › In Time follows the flow from rest at t = 0 to an end time, instead of solving the steady flow. Each step is a full Newton solve of the same equations, with the fluid's inertia added. The steps follow the second-order backward difference formula (BDF2).
- **Steps chosen for accuracy.** The error of each step is estimated by comparing it with a prediction from the steps before. A step that is too inaccurate is taken again, shorter, and the next step is sized for the accuracy asked for. Steps are very short when a lid or an inlet starts at once, and grow as the flow settles. Fixed steps are there too.
- **A gentle start.** Ramp raises the inlets, pressures, moving walls and gravity smoothly from zero over a time you choose.
- **Following it.** While it runs, the Solve panel and the badge show the time reached, the step and its size. Monitors plot each value against time. Stop keeps the last step, and Solve carries on from there. The file keeps every step, and the PDF report and the command line list them.
- **New example.** Cavity started from rest: the lid starts at once and the eddy forms and settles.
- **Checked.** New rows in the verification report:
  - Couette flow and a channel flow started from rest follow their exact series solutions. The channel's centre-line speed, flow rate and wall friction are within 10⁻⁴ while the flow is still rising.
  - Fixed steps are second order in time on Couette flow and on a decaying Taylor–Green vortex, which has convection in it.
  - Steps chosen for an accuracy of 10⁻⁴ keep the error at the end within 10⁻³.
- **Good to know.** The accuracy is per step: errors of the steps add up, so the error at the end can be a few times the accuracy. Adaptive mesh refinement still works on the steady flow only. Boundary values are steady once the ramp ends; boundaries that change in time are not in yet.

## 0.1.15 — 2026-12-17

A guide and a tutorial.

- **The Datum Flow Guide.** A step-by-step guide as a PDF, with pictures of the real window and numbered markers: installing, the window, drawing, physics, meshing, solving, results, values, sweeps, checking an answer, reports and the command line. Help › Guide (or the Guide tile on the File page) downloads the guide of this version from the releases page, checks it against the release's checksums, saves it in Downloads and opens it. Each release from now on carries it.
- **The tutorial.** Help › Tutorial (or the Tutorial tile on the File page) opens a warm rod in a slow water channel that uses every view: a parameter driving the inlet, monitors, a probe, a line across the wake, a seed line, a field from a formula and a sweep of the inlet speed. Each view has a note at the bottom right saying how it was filled in; Next and Back go through them, × hides them and Help › Tutorial Notes shows them again. It is also in Examples, and `flow-cli example tutorial` writes it as a file.
- **Notes in any model.** A model file can carry a note per view; the tutorial is the first to use them.
- **Checked.** The tutorial is solved by the examples test like every other example (converged, mass conserved); its heat from the rod matches the heat carried out by the flow to about 0.15 %.

## 0.1.14 — 2026-12-17

More results: fields from formulas, the flow across any line, and particle paths.

- **Fields from formulas.** Results › Formula: a new field worked out at every point from the solved ones, such as total pressure `p + 0.5*rho*speed^2` or a local Reynolds number `rho*speed*0.01/mu`. Formulas use x, y, u, v, speed, p, T, vort, the fluid's rho, mu, cp and k, and the model's parameters. Colour the view by it, read its range in the Results tree, and find it in the VTU export.
- **The flow across any line.** Every plot line now gives the flow across it (left to right, walking from its first end), and with heat the heat carried across and the mean temperature of the flow crossing it. They show beside the line's chart and in the values table. A line may stick out of the fluid: only the part inside counts.
- **Particle paths.** Results › Seed Line: draw a line, and particles start from points along it (20 to begin with, up to 200) and follow the flow. Dots on each path mark equal steps of time, so you see where the flow is slow. The values table gives how many particles leave through an inlet or outlet, and the shortest, mean and longest time they take. A particle caught in an eddy goes round a closed path and is counted as such.
- **Checked.** New rows in the verification report: the flow across lines drawn anywhere in a channel and in a round pipe equals the exact flow to round-off; a particle a quarter of the way up a channel reaches the outlet in the exact time; a formula gives the exact profile; the flow across a line behind the cylinder equals the flow in to 7 × 10⁻⁶.

## 0.1.13 — 2026-12-17

Adaptive mesh refinement and boundary layers.

- **Adaptive refinement.** Mesh › Adaptive refinement › Refine. Datum Flow meshes, solves and estimates the error of every element from the jump in the velocity's gradient across its edges (Kelly et al. 1983). It then refines where the error is largest and solves again, until the monitor you watch (a drag, a pressure drop, a heat flow) changes by less than your tolerance. The cycles are listed with their element counts and values. The sizes found stay with the model (Clear the refinement removes them), and one Ctrl+Z undoes the whole run.
- **Boundary layers.** Mesh › Boundary layers: layers of thin elements along every wall, each a little thicker than the last. They end on an inlet or outlet where a wall meets one, or in a column standing in the flow ahead of a plate. Layers that would fold at a tight corner or meet across a narrow gap are thinned until they fit.
- **Mesh quality.** Thin layer elements (no wide angle) are counted apart and left out of the angle figures and the thin-triangle warning.
- **Checked.** From a mesh three times coarser than the example's, four cycles of adaptive refinement bring the cylinder benchmark's drag within 1.2 × 10⁻⁷ of the reference. Uniform refinement of the example's mesh stays near 10⁻⁵ up to 24 000 elements. Poiseuille flow stays exact on a layered mesh, and the heated cavity at Ra 10⁶ on a coarse layered mesh is within de Vahl Davis's error band.
- **Good to know.** Datum Flow's quadratic elements already resolve laminar boundary layers well, so layers mainly help on coarse meshes at high Reynolds numbers. They also make each solve slower. Adaptive refinement is the better first step.

## 0.1.12 — 2026-12-10

Round pipes and nozzles: axisymmetric flow.

- **Axisymmetric models.** Physics › Shape of the model › Axisymmetric: draw half a section of a round body above the x-axis (x along the axis, y the radius) and Datum Flow solves the full round flow. Use it for pipes, nozzles, sudden expansions and contractions, valve seats.
- The axis is drawn in the view. The edge on it must be a symmetry line, and the setup check says so if it is not.
- A fully developed inlet from the axis to the wall gets the pipe profile 2U (1 − (r/R)²). A flow rate is for the whole round inlet.
- Flow rates, forces and heat flows are for the whole round body, and the Reynolds number is built on the pipe's diameter. Streamlines follow Stokes's stream function.
- Works with heat, the new boundaries, non-Newtonian fluids and viscosity that follows temperature.
- **Example:** Pipe with a sudden expansion (File › Examples › Flow in channels).
- **Checked.** New rows in the verification report: Hagen–Poiseuille flow in a periodic pipe and with a developed inlet, both exact to round-off; and pipe heat transfer against Shah & London (1978), Chapter V: Nusselt 4.3640 against 48/11 = 4.3636 at constant heat flux, 3.6596 against 3.6568 at constant wall temperature.

## 0.1.11 — 2026-12-10

Fluids that thin or thicken as they are sheared, and viscosity that follows the temperature.

- **Non-Newtonian fluids.** Physics › Fluid › Viscosity: Newtonian, power law (μ = K γ̇ⁿ⁻¹, for paints, slurries, blood, polymer solutions) or Carreau (a power law that levels off at μ₀ and μ∞). The Reynolds number of a power-law fluid is ρ U²⁻ⁿ Lⁿ / K.
- **Viscosity that follows the temperature.** With Heat on, a built-in fluid's viscosity can follow the local temperature from its own table instead of staying at one value. Water's viscosity halves between 20 °C and 50 °C, so warm and cold regions now flow differently.
- The solver works the viscosity out at every point from the local shear rate and temperature, with its full Newton derivative, so these converge as quickly as a Newtonian flow.
- **Example:** Cavity, shear-thinning fluid (File › Examples › Closed boxes).
- **Checked.** New rows in the verification report: a power-law fluid in a channel (n = 0.5 and 1.5) against its exact flow rate (within 1e-5); Couette flow of water between plates at 300 K and 350 K against the exact profile for its changing viscosity (within 4e-6); and the power-law lid-driven cavity against Neofytou (2005) for n = 1.5 (within 0.05%) and Li et al. (2014) for n = 0.5.

## 0.1.10 — 2026-12-10

More kinds of boundary: flow rates, pressure inlets, profiles from formulas and tables, slip walls at any slope, repeating sections, and walls that lose heat to the outside.

- **Inlet by flow rate.** An inlet can be given its flow rate (per the model's depth) instead of a speed; the speed follows from the inlet's length.
- **Inlet profiles from a formula or a table.** The speed across an inlet can be written as a formula in s (0 to 1 along the edge), x, y and the model's parameters, such as `6 * U * s * (1 - s)`, or pasted as a table of place and speed.
- **Pressure inlet.** Flow comes in driven by a pressure held on the edge (Physics › Pressure Inlet).
- **Symmetry and slip walls at any slope.** A symmetry line or a slip wall (no flow across, free to slide) may now slope or curve; before it had to run along x or y.
- **Periodic (repeating) sections.** Two opposite edges can repeat each other: the flow leaving one comes back through the other, the pressure lower by the drop you give. Model one section of a long channel, a row of cylinders or a fin array. A new example, Row of cylinders, shows it.
- **Heat to the outside.** A boundary can lose (or gain) heat through a heat-transfer coefficient h to an outside temperature T∞.
- **Checked.** New rows in the verification report: a periodic channel, slip walls at 30°, conduction to a convective wall, an inlet by flow rate and a pressure inlet against their exact answers; the drag on a periodic row of cylinders against its momentum balance; and heat transfer between parallel plates against Shah & London (1978): Nusselt 8.2351 against 140/17 = 8.2353 at constant heat flux, 7.5385 against 7.5407 at constant wall temperature.
- A library that reads the model file was updated for three security advisories.

## 0.1.9 — 2026-11-28

The sketcher now runs on Datum Flow's own solver.

- **Our own sketch solver.** Constraints and dimensions are written as equations and solved together by a damped Newton method, written for Datum Flow. It counts the sizes still free, finds which points are fully defined, says which constraints conflict, and moves the drawing as little as it must.
- **Our own region finder.** Curves are cut where they cross or touch, loose ends are left out, and the closed regions and holes are traced from what remains.
- Nothing changes in use: the tools, dimensions, constraints and files are as before, and sketches saved by 0.1.7 and 0.1.8 open with their dimensions.
- Dragging a point now goes as near the cursor as the constraints allow, also when the cursor is past where it can go.
- The app is smaller: the outside sketch code is gone.

## 0.1.8 — 2026-11-28

Parameters that drive the model, and sweeps that run it over a range.

- **Parameters.** Solve › Parameters (or Tables › Parameters in the bottom panel): add named values such as U, T_hot or W, each with its kind (speed, temperature, length…) typed in the model's units.
- **Drive a value.** Tie any of these to an expression over the parameters: an inlet's speed, an outlet's pressure, a moving wall's speed, a wall's temperature or heat flux, the fluid's temperature (its properties are read again at it) or its properties, gravity, the depth, the mesh size, a circle's centre and radius, and the sketch's dimensions. Expressions such as `2 * U` or `Re * mu / (rho * D)` use + − × / ^, brackets, pi, sqrt, exp, ln, sin, cos, min, max and more. A driven value is greyed in the tables and follows its parameter after every change; a sketch dimension re-solves the sketch, every boundary kept on its edges.
- **Sweeps.** Solve › Sweep (or the Sweep view in the sidebar): choose a parameter and its values (a list, or a range such as `0.01 to 0.05 in 5`) and run. Each value is meshed and solved on its own; the monitors' final values make a table and a chart per monitor, saved as CSV or PNG. A value that cannot be solved is listed with the reason and the sweep carries on; Stop ends it. The model itself is not changed.
- **Command line.** `flow-cli sweep model.dflow --param U --values 0.01,0.02,0.04 --csv out.csv`.
- **Verified.** A new row of the verification report sweeps the channel's inlet speed over five values: the pressure drop equals 12 μ U L / H² at every one.
- "Converged in 1 iteration" now reads as it should.

## 0.1.7 — 2026-11-28

A sketcher with dimensions and constraints.

- **Geometry › Sketch.** Draw the flow region with lines, rectangles, circles and arcs. Points snap to other points and to the grid; lines drawn level or upright stay that way.
- **Dimensions.** The Dimension tool sizes a line, a circle, an arc, the distance between two points or from a point to a line, and asks for the value at once. Double-click any dimension's value to change it, and the sketch follows. A dimension can be made "measure only".
- **Constraints.** Pick items (Shift adds more) and choose Parallel, Perpendicular, Equal, Tangent, Concentric, Coincident, Midpoint, On curve, Fix or an angle; each shows as a small mark. A constraint that cannot hold is refused, and the message says what it conflicts with.
- **Drag to see what is free.** Drag a point and the sketch moves as far as its constraints allow. The bar says Solved with how many sizes are still free, or Fully defined.
- **Boundaries stay on their edges.** Finish turns the closed regions into the flow region, with circles inside as bodies, in one step that Ctrl+Z undoes. Every boundary keeps its edges through a change of size, and edges keep their names. A boundary whose edge was deleted is kept with no edges, and Messages and Checks say so.
- **The sketch is kept with the model.** It opens again with its dimensions and constraints; shapes drawn the old way open as a new sketch.
- Undo and Redo work inside the sketch while it is open; Cancel leaves the model as it was.

## 0.1.6 — 2026-11-28

The window learns from Datum Mesh: status at a glance, a results tree, tables you type into, hints that close, and examples in folders.

- **Status badges.** Three badges above the view say how things stand: Model (ready, or how many things to fix), Solve (not solved, converged in n steps, stopped) and Balance (how well mass and heat balance). Each opens the place that explains it. They stay in view on every page.
- **Results tree.** The model tree has a Results tab: how the solve ended, every field with its lowest and highest value, the monitors, probes and lines, and the balances. Click a field to show it.
- **Tables.** A Tables tab in the bottom panel lists boundaries, probes, plot lines and monitors. Type into a cell and press Enter; Ctrl+Z undoes it. A value the engine refuses is shown with the reason and put back. Paste rows from a spreadsheet: the rows understood are added, and Messages says how many were left out.
- **Checks you can act on.** Each finding in Checks shows its level and its fix; clicking one selects what it is about (a free edge, a boundary) and opens the right tab. The Checks tab runs the full check when opened.
- **Hints.** Short hint cards over the view close with ×, or for good with "Don't show again". Help › Show Hints Again brings them back.
- **Examples in folders.** File › Examples groups the examples (Flow in channels, Closed boxes, Heat) and has a search.
- **Under the hood.** The cylinder benchmark is now also checked within the intervals of the 1996 paper (drag, lift, recirculation length, pressure difference), and the Grid Convergence Index is tested on all three worked examples of Celik et al. (2008). Two libraries the window uses were updated for security advisories. The engine for the sketcher (next release) is in, not yet in the window.

## 0.1.5 — 2026-11-18

Arcs and rounded corners, smoother colours, readable streamlines, and reports whose tables flow over pages.

- **Arc Side.** Geometry › Arc Side: click a side of a polygon or rectangle, then click where the arc should pass. A point on the side's line makes it straight again.
- **Round Corner.** Geometry › Round Corner: click a corner and type the radius. The arc meets both sides smoothly; where the two sides share a boundary the arc joins it, and otherwise the setup check asks you to give it one.
- **Outlines checked with their arcs.** An arc that would cross another side is refused at once, with the reason, instead of failing later in the mesher.
- **Smoother colours.** Contours now follow each element's curved (quadratic) values instead of four flat pieces per element.
- **Readable streamlines.** Streamlines that would crowd closer than a few pixels are left out, so in a long thin region seen whole (the heat sink) they no longer hide the colours. Zoom in and they come back.
- **Reports that flow.** The PDF report and the printed verification record lay themselves out on the paper chosen: tables split between rows, carry their header onto the next page, say "(continued)", and nothing is cut off. A larger paper or smaller margins give fewer pages.
- Shallow arcs are drawn smoothly in the view.

## 0.1.4 — 2026-11-18

Models open solved, and the colours of results can be fixed by hand.

- **Results kept with the model.** Saving keeps the mesh and the solution in the .dflow file, so a model opens solved: contours, streamlines, probes, values, the residual and monitor history, all without solving again. Solving again starts from the kept answer, so it takes one step. The numbers are stored exactly; a model of 25 000 unknowns makes a file of about 1 MB.
- **Only results that still fit.** If a file's model was changed outside Datum Flow, its results are left out, and Messages says why. The results never belong to another model.
- **Your choice.** File › Options › "Keep results in the file" turns it off for small files.
- **Colour range by hand.** Click the legend, or Results › Range in the properties: set the low and high values the colours run between, for each field. The range is kept with the model, so several models or meshes can be compared in the same colours. Values beyond it take the end colours, and the legend marks them with ≥ and ≤. Automatic sets it back.
- **Command line.** `flow-cli solve model.dflow --save solved.dflow` writes the model with its results, to open solved in the window. Solving a file that keeps results starts from them.

## 0.1.3 — 2026-11-18

The verification report now checks its reference values against the original papers, and the backward-facing step is compared with the experiment.

- **Reference values from the papers.** The lid-driven cavity's values were checked against Botella & Peyret (1998), Tables 6, 9 and 10, and the heated cavity's against de Vahl Davis (1983), Table V. Every row says which table its number comes from.
- **Tighter bands for the heated cavity.** de Vahl Davis gives the error of his own solution: 0.1%, 0.2%, 0.3% and 1% at Rayleigh numbers 10³ to 10⁶ (his Table VII). Datum Flow's Nusselt numbers are compared within those, instead of a flat 1%.
- **New checks.** The largest horizontal and vertical velocities on the cavity's mid-planes at each Rayleigh number, also from de Vahl Davis's Table V.
- **Validation against an experiment.** The backward-facing step is compared with the reattachment lengths measured by Armaly et al. (1983) at Reynolds numbers 100, 150, 300 and 389 (read off their Figure 14). The paper gives no uncertainty for these lengths, so the report says plainly that the 10% band used is a judgement.
- **Fixed:** on fine meshes, the step's reattachment length could be read at a small corner eddy at the foot of the step instead of where the main eddy ends.
- 48 of 48 checks pass. Still from secondary sources: the cylinder benchmark (the pages of the paper with its definitions and results have not been checked) and Kovasznay's exact solution.

## 0.1.2 — 2026-11-18

The Datum sidebar: every view one click away, and a step-by-step Setup for new models.

- **Sidebar.** As in every Datum app: one icon and label per view, Setup first, then Geometry, Physics and Mesh, then Solve and Results, then the pages of numbers: Values, Plots, Checks and Verify. The five views of the model show the 2D view with their ribbon tab; choosing a ribbon tab lights its view in the sidebar. The model tree stays beside it.
- **Setup.** A step-by-step panel on the right: name and units, geometry (or a template), fluid, heat, boundaries, mesh, then check and solve. Each step says what it is for and ticks itself when it is done. It opens by itself for a new blank model; reopen it from Setup in the sidebar. Picking a shape, an edge or a boundary shows its properties, with a button back to the steps.
- **Values page.** The values table on a full page: monitors, flow through each inlet and outlet, pressure drops, forces, heat flows, Nusselt numbers, the mass and heat balances and the extremes. Copy it as a table.
- **Plots page.** The probes in one table, and a chart for every line drawn across the flow, each with the quantity to plot and its CSV.
- **Checks page.** What kind of flow this is (Reynolds, Rayleigh and Prandtl numbers, with the speed and length they come from) and the full setup check. The sidebar shows a count of what needs attention, in red when something stops the solve.
- **Verify page.** The verification record of this version on a full page, as in Help › Verification.
- **Roadmap.** File › Roadmap lists the next releases one by one, each a small three-number version, up to 1.0.0.

## 0.1.1 — 2026-11-12

Mesh, solve and see the results: Datum Flow now simulates 2D steady laminar flow with heat and natural convection, and proves its answers.

- **Mesh.** Mesh › Generate makes the mesh, finer at walls, at corners that stick into the flow and in the wake of bodies, with a size slider and local sizes. The quality report gives the element count, smallest angle and size ratio, and colours the elements on the view.
- **Check before solving.** The Checks tab lists what is missing and how to fix it. Solving is refused, with the reason, when there is no outlet, an edge has no boundary, temperatures are set with heat off, or the flow is probably turbulent ("Re ≈ 12000: this flow is probably turbulent; 0.1 solves laminar flow only.").
- **Solve.** Steady laminar flow, with heat and buoyancy when turned on. Residuals and monitors (drag, pressure drop, outlet temperature and more) are plotted while it runs. Stop at any time and resume. When a solve does not converge, Datum Flow says what to try, and raises the Reynolds or Rayleigh number in steps by itself when a direct solve fails.
- **Results.** Contours of speed, pressure, temperature, vorticity and velocity; streamlines and arrows; colour maps that read well in print (viridis, inferno, cividis, and a blue-white-red map for signed values). Click to place probes, draw a line to plot along it, and read the values table: flow rate through each inlet and outlet, pressure drop, force on each wall, heat flow, Nusselt number, and the mass and heat balances.
- **Examples.** File › Examples: lid-driven cavity (Re 100 and 1000), channel flow, flow past a cylinder (Re 20), backward-facing step, heated cavity (Ra 10³ to 10⁶) and a heat-sink fin channel. Each solves in seconds.
- **Verification.** Help › Verification shows the record of this version: exact solutions reproduced to round-off, errors falling at the method's formal rate, and published benchmarks (cylinder in a channel, lid-driven cavity, heated cavity). 36 of 36 checks pass; the same record is in `docs/VERIFICATION.md`, with what is not verified said plainly.
- **Exports.** A PDF report (inputs, mesh, convergence, results, verification status), VTU for free viewers such as ParaView, CSV of probes and line plots, PNG of the view.
- **Import DXF.** Closed outlines of lines, arcs, circles and polylines become the flow region and the bodies in it.
- **Command line.** `flow-cli solve model.dflow` meshes, checks and solves a model without the window, and writes VTU and CSV files.
- Results are kept while the model is open and are not saved in the file: solve again after opening.

## 0.1.0 — 2026-11-12

The first release: the Datum Flow window, with drawing, fluids and boundaries. Meshing, solving and results follow in 0.1.1 to 0.1.5.

- **The window.** The Datum family's ribbon (Home, Geometry, Physics, Mesh, Solve, Results, Check, View, Help), File page, Options, printing, light and dark themes, and an updater that installs new versions from GitHub.
- **Draw the flow region.** Rectangles, circles and polygons, with arc sides; add shapes or cut them out as bodies in the flow. Type exact coordinates, snap to a grid, name every edge.
- **Templates and examples.** Channel, cavity, step, cylinder in a channel and heated box, and the six worked examples under File › Examples.
- **Choose the fluid.** Water, air or a light oil at a chosen temperature, each property with its unit and its source, or your own values. SI or US units, switchable at any time.
- **Say what each edge is.** Inlets (uniform or fully developed), pressure outlets, fixed and moving walls, symmetry lines, with temperatures and heat fluxes. Edges still without a boundary are drawn dashed in red.
- **Reynolds, Rayleigh and Prandtl numbers** in the status bar as you edit, with a plain warning when the flow is probably turbulent.
- **Files.** `.dflow` models save and open; a damaged file opens as far as it can and says what was left out. Undo and redo for every edit, autosave and recovery.
- Buttons for meshing, solving and results are in place and say which version brings them.
