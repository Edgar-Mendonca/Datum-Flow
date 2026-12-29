// "?" help: a small button beside a tool; a click opens a short card saying what the tool is for
// and how to use it. One place for every explanation, so the whole app teaches itself. Also
// Getting Started, the Glossary and the Shortcuts.
import { For, Show, createSignal } from "solid-js";
import { openDialog, call, toast } from "./store";
import { Dialog } from "./ui";

type Topic = { t: string; what: string; how?: string[]; tip?: string };
export const HELP: Record<string, Topic> = {
  file: { t: "Model", what: "A Datum Flow model is one .dflow file: the drawing, the fluid, the boundaries and the mesh and solver settings. It stays on your computer.",
    how: ["New starts a blank drawing; Examples opens a finished case to try.", "Save (Ctrl+S) writes the file; a recovery copy is kept while you work (File › Options)."] },
  side: { t: "Sidebar", what: "The views of Datum Flow, in the order a simulation is built: Setup, then Geometry, Physics and Mesh, then Solve and Results, then the pages of numbers: Values, Plots, Checks and Verification.",
    how: ["Click a view to open it. The first five show the 2D view with their ribbon tab; the others are pages.", "Setup opens a step-by-step panel on the right, in place of the properties; it opens by itself for a new blank model."] },
  setup: { t: "Setup", what: "A step-by-step guide through a new model: name and units, geometry, fluid, heat, boundaries, mesh, then check and solve. Each step says what it is for and ticks itself when it is done.",
    how: ["Back and Next move between the steps, or click a step's number.", "Skip any step: everything can also be set in the ribbon and on the right.", "Close it with ×; reopen it from Setup in the sidebar."] },
  range: { t: "Colour range", what: "Which values the colours run between. Automatic follows the field from its lowest to its highest value; a range set by hand stays the same as the model changes, so several models or meshes can be compared in the same colours.",
    how: ["Click the legend, or Results › Range in the properties.", "Values beyond the range take the end colours; the legend marks them with ≥ and ≤.", "Automatic sets it back."] },
  plots: { t: "Plots", what: "The values at every probe in a table, and a chart for every line drawn across the flow, with the quantity to plot and a CSV of each." },
  steps: { t: "The steps", what: "A simulation is built left to right along the tabs: draw the geometry, choose the fluid and set the boundaries, mesh, solve, then read the results and check them.",
    how: ["The sidebar on the left opens each step as a view, and Setup walks through them in order; the model tree beside it lists the parts of the model.", "Check › Checks says what is still missing before a solve."] },
  sketch: { t: "Sketch", what: "The sketcher draws the flow region with lines, arcs and circles held by constraints and dimensions. Change a dimension and the region follows; each boundary stays on its edges.",
    how: ["Geometry › Sketch opens it on the model's shapes (or the sketch they were made with). Draw with Line, Rectangle, Circle and Arc; points snap to other points and to the grid, and lines drawn level or upright are kept so.", "Dimension: click a line (its length), a circle (its diameter), an arc (its radius), or two points (their distance); type the size. Double-click a dimension's value to change it.", "Select items (Shift adds more) and pick a constraint: Parallel, Perpendicular, Equal, Tangent, Coincident and others. Drag a point to see what is still free.", "Finish (Enter) makes the closed regions the flow region, in one step that Ctrl+Z undoes; Cancel leaves the model as it was."],
    tip: "The status says Fully defined when nothing can move any more. A boundary whose edge was deleted is kept with no edges, and Checks says so." },
  draw: { t: "Draw", what: "The flow region is drawn from rectangles, circles and polygons. Shapes that add make the region; shapes that subtract cut bodies and holes out of it.",
    how: ["Rectangle and Circle: press, drag, release. Polygon: click each corner; Enter or a double-click closes it, Esc cancels.", "Type exact sizes on the right after drawing.", "A side becomes an arc when you give it a bulge on the right: 1 is a half circle, 0.414 a quarter."],
    tip: "The flow region is everything inside the adding shapes and outside the subtracting ones. Arc Side bends a side through a point you click; Round Corner rounds a corner with a radius you type." },
  solids: { t: "Solid parts", what: "A shape made Solid is a part heat conducts through and nothing flows in: a wall, a fin, a heater, a pipe's wall. It takes its place out of the flow region, is meshed with it, and the temperature and the heat flow carry on across their interface.",
    how: ["Select the shape and set its Role to Solid, then pick a material (copper, aluminium, steels, glass, concrete, nylon) or type your own conductivity, density and specific heat.", "Turn heat on (Physics). Give the solid's outer edges a temperature, a heat flux, heat to the outside, or leave them insulated; they are walls to the flow.", "Edges the solid shares with the fluid need no boundary: heat simply crosses them.", "Values lists each solid's lowest, highest and mean temperature, the heat it gives the fluid across their interface, and its surface efficiency: (mean surface − reference) ÷ (farthest − reference) temperature, a fin's efficiency when the heat-transfer coefficient is even. In time, the heat it stores counts in the balance."],
    tip: "Solids are for plane and round models. Boundary layers cannot be combined with them yet." },
  combine: { t: "Add and subtract", what: "Add makes the next shapes part of the flow region. Subtract makes them bodies in the flow: a cylinder in a channel, a fin, a baffle.",
    how: ["Pick Add or Subtract, then draw.", "Change a shape later with the Add / Subtract switch on the right."] },
  edit: { t: "Edit", what: "Move, rename and delete shapes, and name their edges.",
    how: ["Select: click a shape or an edge. Drag a selected shape to move it; it snaps to the grid.", "Delete removes the selected shape (Del).", "Name every edge you will put a boundary on: the name shows in the view and in the lists."] },
  templates: { t: "Templates", what: "Ready-made drawings to start from: a channel, a cavity, a step, a cylinder in a channel and a heated box. Each comes with its boundaries set, to change as you need.",
    how: ["Click a template: it replaces the open model (you are asked first if there are unsaved changes)."] },
  three: { t: "3D shape", what: "Extrude pushes the drawing out of its plane by a depth; Revolve turns it about a line of the drawing (along x or y, at a position you give) by an angle up to 360°. The 3D shape is part of the model and saved with it; it is meshed in 3D and solved in 3D (steady flow of a fluid of constant viscosity).",
    how: ["Geometry › Extrude or Revolve, then set the depth, or the axis, its position and the angle, on the right (3D shape).", "The region must lie on one side of the revolve's axis; it may touch it (a pipe drawn as its half section).", "Each edge of the drawing becomes a face of the 3D shape, with the same boundary; the drawing itself and its far copy are the end faces (none for a full turn).", "2D Only goes back to the 2D model (Undo brings the 3D shape back)."],
    tip: "In 3D, heat, flow in time, solid parts, periodic boundaries and fluids whose viscosity changes are not solved yet: the checks say so. Choose 2D Only to solve the drawing as before." },
  caps3: { t: "End caps", what: "The two end faces of an extruded or part-turned 3D shape: the drawing's own plane (where the sweep starts) and its far copy (where it ends). They are fixed walls unless you give them a boundary.",
    how: ["Choose one of the model's boundaries, or make a new one for the cap (symmetry, outlet, uniform inlet or moving wall); a new one is listed with the others in Physics, and edited there like any boundary.", "A symmetry cap makes the flow plane: an extruded channel with symmetry caps gives the 2D answer exactly.", "A full turn has no caps."] },
  results3: { t: "3D results", what: "A solved 3D model is shown in the 3D view: its boundary faces coloured by speed, pressure or a velocity component, and a plane cut through the flow (x, y or z = a value) coloured the same way. The engine works out every colour; the Values page lists flow rates, forces, drag and lift, the probes' pressures and the mass balance.",
    how: ["Results in the 3D view's bar colours by the solved field; pick the field beside it (or in the Results tree).", "Cut at x, y or z = shows a plane through the flow; the slider moves it. The faces are drawn faintly so the cut shows through.", "Probes in 3D: give each probe its z (Properties › Probes and lines › z…); Values lists their pressure and speed and the pressure difference between the first two.", "Drag and lift are the forces along and across the oncoming flow in the drawing's plane, from the balance of the solved equations at the wall; coefficients are 2 F / (ρ U² A) with your own area."],
    tip: "3D results are kept while the model is open, not in the .dflow file: solve again after opening it." },
  mesh3: { t: "3D mesh", what: "Mesh › 3D Mesh fills the 3D shape with elements for Taylor–Hood flow in 3D: 27-node bricks (quadratic velocity, linear pressure on the corners) where the region can be mapped or swept, else 10-node tetrahedra. Edge, face and centre nodes lie on the true curves and surfaces.",
    how: ["Elements Automatic tries bricks first and says why when it makes tetrahedra instead (a region of several shapes or with solid parts, one touching the revolve's axis, or bricks that would be badly shaped).", "Bricks come from the mapped and swept mesher of Datum Mesh: a block, an outline of right-angled sides, a disc, a ring, a plate with one round hole, or a long strip with one round hole (cut into a square round the hole and blocks either side).", "Tetrahedra: the drawing's triangles swept into prisms, each cut into three. A tetrahedron with all four corners on the boundary is split at its centre, so every one has a corner inside (what the stability theorem for P2–P1 asks).", "Mesher › Gmsh runs Gmsh, a free mesher you install yourself, as a separate program for other shapes; Datum Flow never includes it. Set where it is here or under File › Options.", "Import Mesh reads a .msh (Gmsh, ASCII) or .inp file; Export .msh writes the mesh with every boundary face named."],
    tip: "The 3D mesh is kept while you work but not saved in the .dflow file: make it again after opening a model." },
  mesh3quality: { t: "3D mesh quality", what: "How good the 3D elements are, each measure 1 (or the cube's and the regular tetrahedron's angles) for the ideal element: the scaled Jacobian at the corners, the Jacobian ratio of the curved element, the aspect ratio, Knupp's skew, and the smallest and largest angles. Below them the checks every mesh must pass.",
    how: ["Elements folded: none may have a Jacobian at or below zero anywhere inside it (a mesh with one is refused).", "Boundary: closed, every face once and outward; ∮ n dA is 0 and ∮ x·n dA is three times the volume for a closed surface.", "Volume: against the exact volume of the shape where it is known (area × depth, or area × the path of its centroid for a revolve).", "Colour by quality paints each face by its element's scaled Jacobian."] },
  view3d: { t: "3D view", what: "The 3D mesh seen from any side: its outer faces coloured by boundary (inlets blue, outlets amber, walls grey, symmetry green, end faces pale, red where an edge has no boundary yet) or by element quality, with the element edges on or off.",
    how: ["Drag to turn, right-drag (or Shift-drag) to pan, the wheel to zoom about the pointer; double-click or Fit to see it all.", "Front looks along z at the drawing, Top from above, Iso turned to show three sides.", "After a 3D solve, Results colours the faces by the solved field, with a plane cut through the flow (see 3D results).", "2D view goes back to the drawing; Mesh › 3D View shows the 3D mesh again."] },
  importdxf: { t: "Import DXF", what: "Brings in outlines from a DXF drawing: closed loops of lines and arcs become shapes." },
  grid: { t: "Grid and snap", what: "The grid is a drawing aid: with Snap on, points you click or drag land on grid points.", how: ["Set the grid step on the right (Geometry).", "Hold Alt while drawing to place a point freely."] },
  fluid: { t: "Fluid", what: "The fluid's properties: density, viscosity, thermal conductivity, specific heat and expansion coefficient, taken at one temperature.",
    how: ["Pick Water, Air or Light oil and the temperature: the values and where they come from are shown.", "Custom lets you type every value, for another fluid or a data sheet."],
    tip: "Properties are constant during a solve. Choose the temperature in the middle of the range you expect." },
  heat: { t: "Heat", what: "With Heat on, the temperature of the fluid is solved too. With Buoyancy on, warm fluid rises (natural convection).",
    how: ["Heat on: give boundaries a temperature or a heat flux, or leave them insulated.", "Buoyancy needs gravity and the reference temperature: the temperature at which the fluid neither rises nor sinks."] },
  boundaries: { t: "Boundaries", what: "A boundary says what happens at edges of the flow region: flow comes in (at a speed, a flow rate or a pressure), flow leaves, a wall, a symmetry line or slip wall, or a repeating (periodic) pair. Every edge needs one.",
    how: ["Add an Inlet, Outlet, Wall or Symmetry, then click its edges in the view.", "Inlet: the mean speed, uniform or fully developed (a parabola between two walls).", "Outlet: the pressure there, usually 0 (pressures are relative to it).", "Wall: the fluid sticks to it. A moving wall has its own velocity (the lid of a cavity).", "Symmetry: no flow across, free to slide along.", "Wall the Rest puts every edge that is still free on a fixed wall."],
    tip: "Edges without a boundary are drawn dashed in red. An inlet's speed can also come from a formula in s (0 to 1 along the edge), x, y, the time t (solving in time; 0 when steady) and the parameters, or from a table pasted from a sheet. Periodic: the flow leaving one edge comes back through the other, the pressure lower by the drop you give; both edges straight, the same length, one a shifted copy of the other. Heat › To the outside: heat leaves at h × (T − T∞)." },
  numbers: { t: "Reynolds, Rayleigh and Prandtl", what: "Three numbers that say what kind of flow this is. Reynolds compares inertia with viscosity; Rayleigh says how strongly buoyancy drives the flow; Prandtl compares how fast momentum and heat spread.",
    how: ["They are worked out from the fluid, the fastest inlet or moving wall, the temperature difference and the reference length.", "Set the reference length under Physics when the automatic one (the inlet's width, or the region's smaller side) is not the one your case is known by."],
    tip: "0.1 solves laminar flow. When the numbers say the flow is probably turbulent, Datum Flow says so before solving." },
  meshsize: { t: "Mesh size", what: "The mesh divides the flow region into small triangles; the solution is worked out on them. Smaller triangles give a more accurate answer and take longer.",
    how: ["Size: the general triangle size (Auto picks a sensible one).", "Walls, Corners and Wake make the mesh finer where the flow changes fastest, as a share of the general size.", "Local sizes set the size on one edge, near a point or in a box."],
    tip: "Solve on two mesh sizes: if the numbers you care about barely change, the mesh is fine enough." },
  meshgen: { t: "Generate the mesh", what: "Makes the mesh from the drawing and the size settings, and reports its quality: how many triangles, the worst angle and how fast sizes change." },
  meshquality: { t: "Mesh quality", what: "How good the triangles are. Thin triangles and sudden jumps in size make the answer less accurate and the solve harder.",
    how: ["Smallest angle: above 30° is good, 20° to 30° fair, below 20° poor.", "Size ratio: how much two neighbouring elements differ in size; a few times is normal where the mesh is refined.", "Colour by quality paints every element green, amber or red in the view; Show zooms to one of the thinnest.", "To improve a poor place: a smaller size there (Local sizes), or a smaller general size."] },
  solve: { t: "Solve", what: "Works out the steady flow (and temperature) on the mesh, or with Solve › In Time follows it from rest. It repeats until the equations are satisfied: the residuals fall as it goes.",
    how: ["Solve starts; Stop ends it at once and keeps the last state; Resume carries on from there.", "The Residuals and Monitors panels at the bottom plot the progress."] },
  time: { t: "Time", what: "Solve the flow as it changes in time, from rest at t = 0 to an end time, instead of the steady flow that no longer changes. For a start-up, a flow that never settles, or vortices shed behind a body.",
    how: ["Solve › In Time, or Solver settings › Time › In time, from rest. Set the end time.", "Steps chosen for accuracy: each step is as long as its estimated error allows (the accuracy is a share of the largest speed). Short steps while the flow changes fast, long ones as it settles. Fixed: every step the same.", "Ramp: the inlets, pressures, moving walls and gravity rise smoothly from zero over this time, for a gentler start.", "Longest step: for a flow that may start to swing (vortices shed behind a body), keep it well under the period, say a twentieth; long steps damp the swinging before it can grow. 0 is a hundredth of the end time.", "Values › Oscillation: for each monitor that settles into a swing, its period, frequency, lowest, highest and mean over the last full period, and the Strouhal number.", "Heating and cooling: with heat on, Start temperature sets the fluid's temperature at t = 0 (0: the reference temperature), and a ramp raises the walls' temperatures and heat fluxes from it. The Heat stored monitor follows the heat the fluid holds; Values › Balances checks that the heat conducted in equals the heat carried out plus the rate the fluid stores it.", "Play it back: a bar over the view plays the frames kept on the way (Time › Frames, 50 by default), or shows any one of them; every field, value, probe and line then reads that moment. Save frames… writes each as a numbered picture, the time in its corner. Frames are kept while the model is open; the file keeps the last time.", "While it runs, the Solve panel shows the time reached; Monitors plots each one against time. Stop keeps the last step; Solve again carries on from there.", "The results are the flow at the last time reached; forces include the fluid's inertia."],
    tip: "The steps follow the second-order backward difference formula (BDF2). Help › Verification has the flows started from rest it was tested on." },
  su2: { t: "SU2, a second solver", what: "Solve › Solver › SU2 solves the model with SU2, a free, open-source finite-volume flow solver you install yourself (su2code.github.io). Datum Flow never includes it: it writes SU2's input files from the model, runs SU2 as a separate program, follows its residuals, and reads its answer back onto Datum Flow's mesh, node for node. The views, values, probes and the report then work on SU2's answer, marked \"SU2\" on the Solve badge, in the results and in the saved file. Use it to compare two independent methods on the same case.",
    how: ["Install SU2 (its Windows release has SU2_CFD.exe in its bin folder), then set where it is under File › Options › SU2 and press Find: the version found is shown. Empty looks in DATUM_SU2, then on the PATH.", "Choose SU2 under Solve › Solver (or the Solver settings), then Solve. SU2 gets the mesh as straight triangles through Datum Flow's corner and midside nodes (four per element), one marker per boundary, the fluid in SI units, and each inlet's speed node by node.", "SU2 is run for steady 2D laminar flow without heat: inlets (any profile or flow rate), outlets at a pressure, fixed and moving walls, symmetry. Heat, flow in time, round bodies, 3D, solid parts, periodic boundaries, pressure inlets and fluids whose viscosity changes are refused by the checks, each with its reason.", "Iterations, residual drop, CFL number and time limit are SU2's own settings (Solver settings › Solved by). Stop ends SU2; the answer it last wrote (every 250 iterations) is shown.", "Forces, flows and pressure drops are worked out from SU2's velocities and pressures with Datum Flow's equations, as for its own answers; SU2's own surface forces are listed beside them under Values (SU2's own forces) as a cross-check.", "Write SU2 Case… writes the files (mesh.su2, case.cfg, inlet.dat) into a folder you choose, to run SU2 yourself; SU2 Log… saves what SU2 printed. File › Options › SU2's files keeps every run's files in a folder of yours."],
    tip: "SU2 is a second-order finite-volume method: on the same mesh it is usually less accurate than Datum Flow's quadratic elements (on the cylinder benchmark's example mesh, within a few tenths of a per cent in drag; on the cavity at Re 1000, about 6% weak in the main eddy's strength). A finer mesh brings it closer." },
  solversettings: { t: "Solver settings", what: "How long and how hard the solver tries.",
    how: ["Iterations: the most steps of one solve.", "Tolerance: stop when the residual has fallen by this factor.", "Picard steps: simple, robust steps before the fast (Newton) steps take over.", "Continuation: for hard cases, the speed or heating is raised step by step from an easy case.", "Grad-div: a stabilisation that helps strong natural convection.", "Stabilisation (SUPG): for fast flows and sharp temperature fronts on coarse meshes, where the plain method shows wiggles: a little smoothing along the flow, worked out from how far each element is from satisfying the equations, so an exact solution is left exact. Plane models only.", "Linear solver: each Picard or Newton step solves one large set of linear equations. Direct (sparse LU) solves it exactly, but its memory grows faster than the mesh: about 2 GB at 120 000 unknowns. Iterative (GMRES with a block preconditioner: multigrid for velocity and temperature, pressure convection–diffusion for the pressure) needs far less (about a quarter at 120 000 unknowns, about 4 GB at a million) and is a little slower where the direct solver fits; its iterations rise slowly as the mesh is refined and with the Reynolds number, and above Re of about 1000 it may not converge. Automatic uses the direct solver up to 300 000 unknowns when its estimated memory fits in the memory free on this computer, and the iterative one otherwise. If the iterative solver does not converge on a step, the direct solver takes that step when it fits, and the solve message says so. The Solve panel names the solver used and its iterations.", "Threads: how many of the computer's cores assemble and solve the equations; 0 (the default) uses them all. The answer does not depend on it. The solve message says how many were used."] },
  resultsfield: { t: "What to show", what: "Colours the flow region by speed, pressure, temperature or vorticity, with arrows and streamlines on top.",
    how: ["Pick the field and the colour map.", "Bands draws steps of colour instead of a smooth shade."] },
  probes: { t: "Probes and line plots", what: "A probe reads the values at a point. A line plot graphs a value along a line you draw, and gives the flow across it.",
    how: ["Results › Probe, then click points in the flow; Esc when done.", "Results › Line Plot, then click the two ends of the line. The plot shows any value along it.", "The flow across the line counts from its left to its right, walking from the first end to the second; with heat, the heat carried across and the mean temperature of the flow crossing it too. The values table lists them for every line."],
    tip: "The flow across any line spanning the flow equals the flow in: a quick check of mass conservation away from the boundaries." },
  paths: { t: "Particle paths", what: "Particles start from points evenly along a seed line and are carried by the flow. Each path is drawn with a dot at every equal step of time, so dots far apart are fast flow and close dots slow flow.",
    how: ["Results › Seed Line, then click the two ends of the line particles start from.", "Set how many particles (1 to 200) under Probes and lines on the right; Results › Paths shows or hides them.", "The values table gives, for each seed line, how many particles leave through an inlet or outlet and the shortest, mean and longest time they take: the time fluid spends in the region.", "A particle in an eddy goes round a closed path and comes back where it started; that is counted too."],
    tip: "The flow is steady, so a particle path is also a streamline; unlike the streamlines it says how long the trip takes." },
  guide: { t: "Guide", what: "The Datum Flow Guide: a step-by-step PDF with pictures of the window, from drawing a model to checking its results.",
    how: ["Help › Guide, or the Guide tile on the File page.", "The guide of this version downloads from the releases page on GitHub, is checked against its checksum, is saved in your Downloads folder and opens."] },
  tutorial: { t: "Tutorial", what: "A guided example: a warm rod in a slow water channel that uses every view, with a note on each saying how it was filled in.",
    how: ["Help › Tutorial opens it (you are asked first if the open model has unsaved changes).", "Follow the note at the bottom right; Next and Back go through the views in the sidebar's order.", "× hides the notes; Help › Tutorial Notes shows them again.", "It is a model like any other: change it freely, and save it to keep it."] },
  formulas: { t: "Fields from formulas", what: "A new field worked out from the solved ones at every point, such as total pressure p + 0.5*rho*speed^2. Colour the view by it, see its range in the Results tree, and find it in the VTU export.",
    how: ["Results › Formula, or Add a formula… under Fields from formulas on the right.", "Use x, y, u, v, speed, p, T (with heat), vort, the fluid's rho, mu, cp and k, and the parameters; all in SI units (m, m/s, Pa, K).", "Choose how it is shown (a pressure, a speed, a plain number…) so the legend has the right unit.", "Double-click a formula to change it."],
    tip: "Where a formula has no value (a division by zero) the view leaves the place uncoloured." },
  params: { t: "Parameters", what: "Named values that drive the model. A parameter U can set an inlet's speed, T a wall's temperature, W a sketch dimension; change the parameter and every value it drives follows.",
    how: ["Bottom panel › Tables › Parameters: Add a parameter, give it a name, a value and its kind (the value is typed in the model's units).", "Drive a value: pick what it sets (the list holds the inlet speeds, wall temperatures, the fluid's temperature and properties, circles' sizes and the sketch's dimensions) and type an expression such as U, 2 * U or Re * mu / (rho * D).", "Expressions use + − × / ^, brackets, pi and sqrt, abs, exp, ln, log10, sin, cos, tan, min, max; their numbers are in SI units (m, m/s, Pa, K)."],
    tip: "A value set by a parameter is greyed in the tables: change the parameter instead. The fluid's temperature re-reads the fluid's properties at that temperature." },
  sweep: { t: "Sweep", what: "Run one model over a list of values of one parameter, and read the monitors' final values as a table and a chart: pressure drop against speed, heat flow against temperature, drag against size.",
    how: ["Make a parameter drive the value to vary (Parameters), and add the monitors to collect (Tables › Monitors).", "Solve › Sweep: choose the parameter and type its values, separated by commas, or a range such as 0.01 to 0.05 in 5.", "Run the sweep: each value is meshed and solved from scratch on its own; Stop ends it after the current value's iteration.", "CSV saves the table; PNG saves a chart."],
    tip: "The model itself is not changed by a sweep. A value that cannot be meshed or solved is listed with the reason, and the sweep carries on." },
  layers: { t: "Boundary layers", what: "Layers of thin elements stacked along every wall, each a little thicker than the one before, where the velocity and temperature change fastest.",
    how: ["Mesh › Boundary layers: how many, the first layer's thickness (0: a tenth of the element size at the walls) and how much each grows.", "Where a wall meets an inlet or outlet, the layers end on it; ahead of a plate in a stream they end in a column standing in the flow.", "Layers that would fold at a tight corner or meet across a narrow gap are made thinner until they fit; if even that fails, the mesher says so."],
    tip: "Datum Flow's quadratic elements resolve laminar boundary layers well without layers; they pay off on coarse meshes at high Reynolds numbers, where the layer at the wall is very thin. They make each solve slower." },
  adapt: { t: "Adaptive refinement", what: "Datum Flow refines the mesh where the estimated error is largest, solves again, and repeats until the value you watch stops changing.",
    how: ["Add a monitor for the value that matters (a drag, a pressure drop, a heat flow), then Mesh › Adaptive refinement › Refine.", "Each cycle meshes, solves, estimates the error of every element from the jump in the velocity's gradient across its edges (Kelly et al. 1983) and halves the elements holding half of it.", "It stops when the value changes by less than the tolerance between two cycles, after the cycles allowed, or before the next mesh would pass the most elements allowed.", "The sizes found are kept with the model; Clear the refinement goes back to the plain mesh."],
    tip: "Start from a coarse mesh: refinement puts the elements where the flow needs them." },
  axisymmetric: { t: "Axisymmetric models", what: "A round body with flow along its axis (a pipe, a nozzle, a valve seat, a sudden expansion) is solved on half of one section: the x-axis is the axis and y the radius. The answer is the full 3D flow, because it is the same all the way round.",
    how: ["Physics › Shape of the model › Axisymmetric.", "Draw only the half above the x-axis; the edge on the axis must be a Symmetry boundary (the setup check says so).", "A fully developed inlet from the axis to the wall gets the pipe profile 2U (1 − (r/R)²); a flow rate is for the whole round inlet.", "Flow rates, forces and heat flows are for the whole round body; the Reynolds number is built on the pipe's diameter."],
    tip: "Flow that swirls round the axis is not included yet." },
  viscosity: { t: "Viscosity", what: "How thick the fluid is, and how that changes. Newtonian fluids (water, air, oils) have one viscosity at a temperature. Many others thin or thicken as they are sheared: paints, slurries, blood, food, polymer solutions.",
    how: ["Power law: μ = K γ̇ⁿ⁻¹, where γ̇ is the shear rate. K is the viscosity at 1/s; n below 1 thins, above 1 thickens. Its Reynolds number is ρ U²⁻ⁿ Lⁿ / K.", "Carreau: μ = μ∞ + (μ₀ − μ∞)(1 + (λ γ̇)²)^((n−1)/2): a power law that levels off at both ends, so it stays finite where the fluid is still.", "With Heat on, a built-in fluid's viscosity can follow the local temperature from its own table."],
    tip: "A power law with n well below 1 grows very thick where the fluid hardly shears (the middle of a channel, the core of an eddy); the solver keeps it finite with a tiny shear rate, far below the flow's own." },
  values: { t: "Values", what: "The numbers engineers need: flow rate through an edge, pressure drop between two edges, drag and lift on a body, wall heat flow and the Nusselt number. Solved in time, they are the values at the last time reached, and Oscillation gives each swinging monitor's period, extremes and the Strouhal number." },
  export: { t: "Export", what: "Results as files for other tools: VTU for 3D viewers, CSV of probes and line plots, a PNG of the view, and a PDF report." },
  checks: { t: "Checks", what: "What must be right before a solve: every edge has a boundary, there is a way out for the flow, temperatures are set only with Heat on, and the flow is laminar. In the bottom panel each finding has its level (! must be fixed, ⚠ worth a look, ✓ fine), the text and the fix; click it to select the boundary, edge or shape it is about. A problem with the drawing itself leads the list.",
    how: ["Each line says what is wrong and where; click it to go there."] },
  verification: { t: "Verification", what: "Every release of Datum Flow solves a set of cases with known answers and shows the comparison: computed against reference, the error, the tolerance, and pass or fail." },
  show: { t: "Show", what: "What the view draws besides the model: the grid, edge names, and the panels around the view." },
  zoom: { t: "Zoom", what: "Move around the drawing.", how: ["Wheel: zoom at the pointer.", "Drag with the middle or right button, or hold Space and drag: pan.", "Fit (F) shows the whole model."] },
  theme: { t: "Theme", what: "Light, dark, or Auto, which follows the Windows setting." },
  units: { t: "Units", what: "SI (m, m/s, Pa, °C) or US (ft, ft/s, psi, °F), per model. Switching converts every number shown; the model itself does not change." },
  tree: { t: "Model tree", what: "Everything in the model, in the order you set it up: Geometry, Fluid, Boundaries, Mesh, Solver, Results. Click a line to see and change it on the right." },
  inspector: { t: "Properties", what: "The values of what is selected in the tree or the view. Changes apply as you type them; Undo (Ctrl+Z) takes them back." },
  bottom: { t: "Bottom panel", what: "Residuals and Monitors plot a solve as it runs. Checks lists what to fix before solving. Tables shows the boundaries, probes, lines and monitors to type into. Messages keeps what Datum Flow told you." },
  badges: { t: "Status badges", what: "Three words above the view say where the model stands, kept apart on purpose: Model (does the setup check find anything that stops a solve), Solve (not solved, converged, stopped or did not converge) and Balance (after a solve: the net flow over the flow in, and for heat the heat carried out against the heat conducted in). None of them says the answer is right: that is for you to judge.",
    how: ["Click Model to open Checks, Solve to open the solve's report, Balance to open Values.", "Point at a badge to read what it means now."] },
  resultstree: { t: "Results tree", what: "The Results tab of the model tree lists what the last solve found: how it ended, each field with its range in the model's units (lowest to highest for pressure, temperature, vorticity and the stream function; the largest for speed), the monitors' final values, the probes and lines, and the mass and heat balance.",
    how: ["Click a field to colour the view by it.", "Click Probes and lines to open Plots, Checks or Values to open Values."] },
  tables: { t: "Tables", what: "The boundaries, probes, plot lines and monitors as tables in the bottom panel, typed into in place in the model's units. Each change is an ordinary edit: Undo takes it back, and a value the model cannot take is refused with the reason in Messages.",
    how: ["Type into a cell and press Enter or leave the cell; Esc puts it back.", "Paste from a sheet (Probes and Lines): copy rows from a spreadsheet, x and y for a probe or x₁, y₁, x₂, y₂ for a line, with a name first if you like. Rows that are not understood, such as a heading, are left out and counted in Messages.", "× at the end of a row deletes it."] },
  hints: { t: "Hints", what: "Small cards over the view that say what to do next: how to start drawing, how to read the results. × closes a hint for now; Don't show again closes it for good on this computer.",
    how: ["Help › Show Hints Again brings every hint back."] },
  examples: { t: "Examples", what: "Solved-ready models to learn from and start with, in folders: Flow in channels, Closed boxes and Heat. Each opens as a new model with its boundaries, mesh and solver set.",
    how: ["Type in the search box to find examples by any word of their title or description."] },
  print: { t: "Print", what: "Prints the view, or saves it as a PDF, with a header and footer.", how: ["Choose the paper, orientation and margins on the left; the page on the right is what prints.", "Header and footer boxes take codes such as &[Model], &[Date] and &[Page]."] },
  options: { t: "Options", what: "Settings for Datum Flow on this computer: the theme, what happens at start-up, the recovery copy, where Gmsh and SU2 are (programs you install yourself), defaults for new models, printing, and updates." },
  update: { t: "Updates", what: "Datum Flow checks GitHub for a new version when it starts. An update downloads, is checked against its published checksum, installs and restarts the app." },
};

/** The small "?" beside a tool. */
export const Help = (p: { k: string }) => <button class="help" title={`What is ${HELP[p.k]?.t ?? "this"}?`} onClick={e => { e.stopPropagation(); helpCard(p.k); }}>?</button>;

export const helpCard = (k: string) => openDialog(() => {
  const h = HELP[k];
  return (
    <Dialog title={h?.t ?? "Help"}>
      <div class="helpcard"><p>{h?.what}</p>
        <Show when={h?.how}><h4>How to use it</h4><ul><For each={h!.how}>{x => <li>{x}</li>}</For></ul></Show>
        <Show when={h?.tip}><p class="muted">{h!.tip}</p></Show></div>
    </Dialog>
  );
});

/** Help › What Is This Tool?: every card in one list. */
export const allHelp = () => openDialog(() => (
  <Dialog title="What is this tool?" wide>
    <div class="helpall"><For each={Object.entries(HELP)}>{([, h]) => <section><h4>{h.t}</h4><p>{h.what}</p><Show when={h.how}><ul><For each={h.how}>{x => <li>{x}</li>}</For></ul></Show></section>}</For></div>
  </Dialog>
));

const STEPS: [string, string[]][] = [
  ["1 · Draw the geometry", ["Start from a template (Geometry › Templates) or File › Examples, or draw: Geometry › Rectangle, Circle or Polygon.", "The flow region is what the adding shapes cover; Subtract cuts bodies out of it (a cylinder, a fin).", "Type exact coordinates on the right. Name the edges you will use."]],
  ["2 · Set the flow", ["Physics › Fluid: water, air, a light oil, or your own values.", "Physics › Boundaries: an inlet with its speed, an outlet, walls, symmetry lines. Click the edges each one applies to.", "For heat: turn Heat on and give boundaries a temperature or a heat flux; turn Buoyancy on for natural convection.", "The status bar shows the Reynolds number. Datum Flow 0.1 solves steady laminar flow in 2D."]],
  ["3 · Mesh and solve", ["Mesh › Generate makes the triangles and reports their quality. Refine near walls, corners and wakes.", "Solve › Solve starts. Watch the residuals fall in the bottom panel; Stop and Resume work at any time.", "If it does not converge, the message says what to try: a finer mesh somewhere, or raising the speed in steps."]],
  ["4 · See and check the results", ["Results: contours of speed, pressure, temperature and vorticity, arrows and streamlines, probes and line plots.", "Results › Values: flow rate, pressure drop, drag and lift, heat flow and Nusselt number.", "Check: the checks before a solve, and Help › Verification: the cases with known answers this version was tested on."]],
];
/** Help › Guide: the shell downloads this version's guide (PDF), checks it against the release's
 *  checksums, saves it in Downloads and opens it. */
export const guide = async () => {
  toast("Downloading the Datum Flow Guide…", true);
  const p = await call<string>("guide");
  if (p) toast(`The guide is saved as ${p} and opens now.`, true);
};
export const tutorial = () => import("./tour").then(m => m.tutorial());
export const tutorialNotes = () => import("./tour").then(m => m.toggleTour());

export const gettingStarted = () => openDialog(() => (
  <Dialog title="Getting started" wide>
    <div class="helpall start">
      <p>Datum Flow simulates fluid flow in two dimensions: you draw the region the fluid moves in, say what the fluid is and what happens at the edges, and it works out the velocity, pressure and temperature everywhere. Coming from another simulation tool? The steps are the ones you know, in plain words, left to right along the tabs.</p>
      <For each={STEPS}>{([t, items]) => <section><h4>{t}</h4><ul><For each={items}>{x => <li>{x}</li>}</For></ul></section>}</For>
      <p class="muted">A quick first run: File › Examples › Flow past a cylinder, then Mesh › Generate and Solve › Solve.</p>
    </div>
  </Dialog>
));

export const GLOSSARY: [string, string][] = [
  ["Grid Convergence Index", "A way to say how much an answer still depends on the mesh: solve on three meshes, each finer than the last, and see how the value changes. The index is an error band for the finest mesh (Celik and others, 2008). The verification report uses it."],
  ["Mass balance", "What flows in must flow out. Datum Flow adds up the flow through every boundary; the sum should be next to nothing beside the flow coming in. It is listed under Results › Values."],
  ["Newton iteration", "The fast way the solver closes in on the answer: each step uses how the equations change with the flow, so the error roughly squares every step. It needs a fair starting point, which a few Picard steps give."],
  ["Stream function", "A quantity whose level lines are the streamlines. The difference between two lines is the flow passing between them."],
  ["Boundary condition", "What you tell the solver about an edge of the flow region: flow comes in here at this speed, leaves there, this is a wall. Every edge needs one."],
  ["Boussinesq approximation", "A way to model natural convection: the density is taken as constant except in the buoyancy force, which grows with the temperature difference. Good for small temperature differences."],
  ["Buoyancy", "Warm fluid is lighter and rises; cool fluid sinks. With Buoyancy on, temperature differences drive the flow."],
  ["CFD", "Computational fluid dynamics: working out how a fluid moves by solving its equations on a mesh."],
  ["Continuation", "Reaching a hard case in steps: solve an easy one (slow flow, weak heating) and raise the speed or heating bit by bit, each solve starting from the last."],
  ["Contour", "A picture of a value over the flow region, drawn in colours: where the speed is high, where the pressure is low."],
  ["Convergence", "The solver repeats its calculation, and each round should change the answer less. When the residuals have fallen far enough, the solve has converged and the answer can be used."],
  ["Drag and lift", "The force of the flow on a body: drag along the flow, lift across it."],
  ["Element", "One triangle of the mesh. Datum Flow's triangles have six nodes, so they can follow curved edges and curved flow."],
  ["Flow rate", "How much fluid passes through an edge each second (per metre of depth in 2D)."],
  ["Fully developed flow", "Flow far along a channel, where the velocity profile no longer changes: a parabola between two walls when laminar."],
  ["Grad-div stabilisation", "A small extra term that keeps the computed flow free of spurious sources. It helps strong natural convection."],
  ["Heat flux", "Heat passing through a surface per second and per unit area (W/m²)."],
  ["Inlet", "An edge where fluid enters at a known speed."],
  ["Laminar flow", "Smooth, layered flow, at low Reynolds numbers. Datum Flow 0.1 solves laminar flow."],
  ["Mesh", "The flow region divided into small triangles. The solution is worked out on them; a finer mesh gives a more accurate answer."],
  ["Mesh independence", "The answer should not depend on the mesh: solve on a finer mesh and compare. If the numbers barely change, the mesh is fine enough."],
  ["Monitor", "A number watched while the solver runs, such as the drag on a body. When it stops changing, the answer has settled."],
  ["Natural convection", "Flow driven only by temperature differences: air rising from a warm wall."],
  ["Newton's method", "A fast way to solve the flow equations once the answer is roughly known: each step roughly squares the accuracy."],
  ["No-slip wall", "At a solid wall the fluid moves with the wall: it does not slide along it."],
  ["Nusselt number", "How much more heat crosses a fluid layer than conduction alone would carry. 1 means still fluid; larger means the flow carries heat."],
  ["Outlet", "An edge where fluid leaves freely, at a known pressure."],
  ["Picard iteration", "A simple, robust way to solve the flow equations: each step uses the last step's velocity. Slower than Newton, but it starts from anywhere."],
  ["Prandtl number", "A property of the fluid: how fast momentum spreads compared with heat. About 0.7 for air, 7 for water."],
  ["Pressure drop", "The pressure lost between two places, here between two edges: what a pump or fan has to overcome."],
  ["Probe", "A point where you read the values."],
  ["Rayleigh number", "How strongly buoyancy drives the flow compared with what damps it. Low: heat is conducted. High: convection, then turbulence."],
  ["Recirculation", "A region where the flow turns back on itself, such as behind a step or a body."],
  ["Residual", "How far the current answer is from satisfying the equations. The solver drives it down; a fall of many powers of ten means convergence."],
  ["Reynolds number", "Inertia compared with viscosity: speed × length × density ÷ viscosity. Low: smooth laminar flow. High: turbulent flow."],
  ["Steady flow", "Flow that does not change with time."],
  ["Strouhal number", "How often vortices are shed behind a body: frequency × size / speed. About 0.2 to 0.3 for a cylinder over a wide range of Reynolds numbers."],
  ["Time step", "How far in time one step of a solve in time goes. Datum Flow chooses each one from an estimate of its error, or keeps them fixed."],
  ["Streamline", "A line the fluid follows. Close together: fast flow. Closed loops: an eddy."],
  ["Symmetry", "An edge the flow does not cross and slides along freely: the middle line of a symmetric case, so only half needs solving."],
  ["Turbulent flow", "Irregular, swirling flow at high Reynolds numbers. It needs a turbulence model, which arrives in a later version."],
  ["Verification", "Proof that the solver solves its equations correctly: cases with known answers, solved and compared."],
  ["Viscosity", "How strongly a fluid resists being sheared: honey has a high viscosity, air a low one."],
  ["Vorticity", "How fast the fluid spins locally. High near walls and in eddies."],
];
export const glossary = () => openDialog(() => {
  const [q, setQ] = createSignal("");
  const list = () => [...GLOSSARY].sort((a, b) => a[0].localeCompare(b[0])).filter(([t, d]) => (t + " " + d).toLowerCase().includes(q().toLowerCase()));
  return (
    <Dialog title="Glossary" wide>
      <input class="gsearch" placeholder="Search the terms" value={q()} onInput={e => setQ(e.currentTarget.value)} />
      <dl class="glossary"><For each={list()} fallback={<p class="muted">No term matches.</p>}>{([t, d]) => <><dt>{t}</dt><dd>{d}</dd></>}</For></dl>
    </Dialog>
  );
});

export const SHORTCUTS: [string, string][] = [
  ["Ctrl+N", "New model (the File page)"], ["Ctrl+O", "Open"], ["Ctrl+S", "Save"], ["Ctrl+Shift+S", "Save As"], ["Ctrl+P", "Print"],
  ["Ctrl+Z", "Undo"], ["Ctrl+Y", "Redo"], ["Ctrl+K", "Tell me what you want to do"], ["F1", "Shortcuts"],
  ["F", "Fit the model in the view"], ["Wheel", "Zoom at the pointer"], ["Space + drag", "Pan (also the middle or right button)"],
  ["Esc", "Cancel the drawing, back to Select"], ["Enter", "Close the polygon being drawn"], ["Del", "Delete the selected shape or boundary"], ["Alt", "While drawing: do not snap to the grid"],
];
export const shortcuts = () => openDialog(() => (
  <Dialog title="Keyboard shortcuts">
    <table class="tbl keys"><tbody><For each={SHORTCUTS}>{([k, d]) => <tr><td><kbd>{k}</kbd></td><td>{d}</td></tr>}</For></tbody></table>
  </Dialog>
));
