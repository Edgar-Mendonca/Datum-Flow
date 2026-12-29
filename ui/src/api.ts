// Calls into the Rust shell and the shapes it returns (they mirror crates/flow-core/src/model.rs
// and wire.rs; the file and the engine are in SI units, the window converts with `out.units`).
declare global {
  interface Window { __TAURI__?: { core: { invoke: (cmd: string, args?: object) => Promise<any> }; event: { listen: (e: string, f: (x: { payload: any }) => void) => Promise<() => void> } } }
}

export const invoke = <T = any>(cmd: string, args?: object): Promise<T> =>
  window.__TAURI__ ? window.__TAURI__.core.invoke(cmd, args) : Promise.reject("Datum Flow must run inside its desktop window.");
export const listen = (e: string, f: (p: any) => void) => window.__TAURI__?.event.listen(e, x => f(x.payload));

export type Pt = [number, number];
export type Geom = { type: "poly"; pts: Pt[]; bulge: number[] } | { type: "circle"; c: Pt; r: number };
export interface Shape { id: number; name: string; hole: boolean; geom: Geom; edges: string[]; solid?: Solid | null }
/** A solid part's material (SI): conductivity W/m·K, density kg/m³, specific heat J/kg·K. */
export interface Solid { material: string; k: number; rho: number; cp: number }
/** The materials to pick from (crates/flow-core/src/model.rs MATERIALS): rounded handbook values at about 300 K. */
export const MATERIALS: [string, number, number, number][] = [["Copper", 401, 8933, 385], ["Aluminium", 237, 2702, 903], ["Carbon steel", 60.5, 7854, 434], ["Stainless steel", 14.9, 7900, 477], ["Glass", 1.4, 2225, 835], ["Concrete", 1.4, 2300, 880], ["Polymer (nylon)", 0.25, 1140, 1670]];
export interface EdgeRef { shape: number; edge: number }
/** How the viscosity depends on the shear rate (absent: Newtonian, `mu`). */
export type Viscosity = { type: "newtonian" } | { type: "power_law"; k: number; n: number } | { type: "carreau"; mu0: number; mu_inf: number; lambda: number; n: number };
export interface Fluid { preset: string; name: string; at: number; rho: number; mu: number; k: number; cp: number; beta: number; source: string; viscosity?: Viscosity; mu_follows_t?: boolean }
export interface Physics { heat: boolean; buoyancy: boolean; gravity: Pt; t_ref: number; length: number; depth: number; axisymmetric?: boolean; turbulence?: Turbulence }
/** The turbulence model (0.2.15): laminar, or Spalart–Allmaras with ν̃/ν at inlets. Absent: laminar. */
export interface Turbulence { model: "laminar" | "spalart_allmaras"; inlet_ratio: number }
export type Profile = "uniform" | "parabolic" | "duct" | "formula" | "table";
/** An inlet gives a mean speed, or a flow rate when `rate` is set; a formula (in s, x, y and the
 *  parameters) or a table of [s, speed] gives the speed across it for those profiles. */
export type Inlet = { type: "inlet"; speed: number; profile: Profile; rate?: number | null; formula?: string; table?: Pt[] };
export type BcKind = Inlet | { type: "outlet"; pressure: number } | { type: "pressure_inlet"; pressure: number } | { type: "wall"; u: Pt } | { type: "symmetry" } | { type: "periodic"; partner: number; pressure_drop: number };
export type HeatBc = { type: "insulated" } | { type: "temperature"; t: number } | { type: "flux"; q: number } | { type: "convective"; h: number; t_inf: number };
export interface Boundary { id: number; name: string; edges: EdgeRef[]; kind: BcKind; heat: HeatBc }
export type Target = { type: "edge"; shape: number; edge: number } | { type: "point"; x: number; y: number } | { type: "box"; x0: number; y0: number; x1: number; y1: number };
export interface Refine { at: Target; size: number }
export interface Layers { count: number; first: number; growth: number }
export interface Adapt { monitor: string; tol: number; cycles: number; max_elements: number }
export interface MeshSettings { size: number; wall: number; corner: number; wake: number; growth: number; min_angle: number; refine: Refine[]; layers?: Layers; adapted?: [number, number, number][]; adapt?: Adapt }
export interface AdaptCycle { elements: number; unknowns: number; value: number; change: number | null; seconds: number }
export interface SolverSettings { max_iter: number; tol: number; picard: number; continuation: "auto" | "always" | "off"; grad_div: number; allow_turbulent: boolean; time?: TimeSettings; supg?: boolean; linear?: "auto" | "direct" | "iterative"; threads?: number; external?: "own" | "su2" | "openfoam"; su2?: Su2Settings; openfoam?: OpenFoamSettings }
/** How SU2 is run (crates/flow-core/src/model.rs Su2Settings, 0.2.13). */
export interface Su2Settings { iterations: number; orders: number; cfl: number; limit: number }
export const SU2_DEFAULT: Su2Settings = { iterations: 20000, orders: 8, cfl: 1000, limit: 1800 };
/** How OpenFOAM is run (crates/flow-core/src/model.rs OpenFoamSettings, 0.2.14). */
export interface OpenFoamSettings { iterations: number; residual: number; limit: number }
export const OPENFOAM_DEFAULT: OpenFoamSettings = { iterations: 20000, residual: 1e-7, limit: 1800 };
/** Solving in time (crates/flow-core/src/model.rs TimeSettings); absent from the file while off and unchanged. */
export interface TimeSettings { on: boolean; end: number; step: number; adaptive: boolean; accuracy: number; ramp: number; max_steps: number; max_step: number; frames: number; start_temperature: number }
export const TIME_DEFAULT: TimeSettings = { on: false, end: 1, step: 0, adaptive: true, accuracy: 1e-3, ramp: 0, max_steps: 5000, max_step: 0, frames: 50, start_temperature: 0 };
export type MonitorKind =
  | { type: "drag" | "lift" | "flow_rate" | "mean_temperature" | "heat_flow" | "nusselt"; boundary: number }
  | { type: "pressure_drop"; from: number; to: number } | { type: "speed" | "temperature"; x: number; y: number } | { type: "heat_stored" };
export interface Monitor { name: string; kind: MonitorKind }
export interface Probe { name: string; x: number; y: number; z?: number }
export interface Line { name: string; a: Pt; b: Pt; n: number }
/** A field worked out by a formula over the solved fields (`kind` a unit kind, "" a plain number). */
export interface FieldFormula { name: string; expr: string; kind: string }
/** A seed line: `n` particles start evenly along it and follow the flow. */
export interface Seed { name: string; a: Pt; b: Pt; n: number }
export interface View { field: string; map: string; arrows: boolean; streamlines: boolean; paths?: boolean; mesh: boolean; bands: number; ranges?: Record<string, [number, number]> }
export interface Model {
  name: string; notes: string; units: "SI" | "US"; grid: number; shapes: Shape[]; fluid: Fluid; physics: Physics; boundaries: Boundary[];
  mesh: MeshSettings; solver: SolverSettings; monitors: Monitor[]; probes: Probe[]; lines: Line[]; formulas?: FieldFormula[]; seeds?: Seed[]; tour?: Record<string, string>; view: View;
  sketch?: unknown; params: Param[]; uses: Use[]; sweep: Sweep; three?: Three | null;
}
/** How the drawing becomes a 3D shape (0.2.11): lengths m, angles radians (crates/flow-core/src/model.rs Three). */
export type Sweep3 = { type: "extrude"; depth: number } | { type: "revolve"; axis: "x" | "y"; at: number; angle: number };
export interface Three { sweep: Sweep3; elements: "auto" | "bricks" | "tets"; mesher: "own" | "gmsh"; size: number; layers: number; start?: number; end?: number }
/** A field of a 3D solution (0.2.12, crates/flow-cli/src/three.rs Field3): a value at every node of the 3D view's surface,
 *  and a plane cut through the flow (three points of x y z per triangle, a value per point). */
export interface Slice3 { points: number[]; values: number[] }
export interface Field3 { id: string; name: string; kind: string; surface: number[]; slice: Slice3 | null; min: number; max: number }
/** One metric of the 3D quality report. */
export interface Metric3 { key: string; name: string; definition: string; min: number; max: number; mean: number; edges: number[]; counts: number[]; worst: number }
export interface Report3 {
  kind: string; elements: number; nodes: number; corners: number; unknowns: number; metrics: Metric3[]; inverted: number; overlaps: number; open_edges: number; inward: number; untagged: number;
  no_inner_vertex: number; split: number; volume: number; geometry_volume: number | null; volume_error: number | null; normal_sum: number; flux_error: number; tags: { faces: number; area: number }[]; method: string; choice: string;
}
/** A boundary tag of the 3D mesh: the sweep of a 2D edge ("edge", with its boundary), a cap, or a named surface. */
export interface Tag3 { name: string; kind: "edge" | "start" | "end" | "named"; boundary: number; bname: string; bc: string; faces: number; area: number }
/** The 3D mesh as the window draws it (crates/flow-cli/src/three.rs Mesh3View). */
export interface Mesh3View { nodes: number[]; tris: number[]; tri_tag: number[]; tri_q: number[]; tri_edges: number[]; tags: Tag3[]; report: Report3; bounds: [number, number, number, number, number, number]; seconds: number; imported: string | null; hex: boolean }
/** A named value (SI) that drives the model; `kind` is a unit kind ("" a plain number, "angle" radians). */
export interface Param { name: string; value: number; kind: string; note: string }
/** One value of the model set by an expression over the parameters. */
export interface Use { target: string; expr: string }
export interface Sweep { param: string; values: number[] }
/** A value parameters can drive (from the engine). */
export interface ParamTarget { id: string; label: string; kind: string; value: number }
export interface SweepRow { value: number; converged: boolean; iterations: number; seconds: number; message: string; monitors: (number | null)[] }
export interface SweepTable { param: string; kind: string; monitor_names: string[]; monitor_kinds: string[]; rows: SweepRow[]; stopped: boolean }
export interface SweepProgress { done: number; total: number; value: number; row: SweepRow | null; iteration: number }
export interface Unit { factor: number; offset: number; label: string }
export interface Numbers { speed: number; length: number; dt: number; re: number; ra: number; pr: number; through: boolean }
export interface EdgeInfo { shape: number; edge: number; name: string; boundary: number; length: number; interface?: boolean }
export interface Named { id: string; title: string; about: string; folder: string }
/** What the window gets after every action. */
export interface Out {
  m: Model; can_undo: boolean; can_redo: boolean; revision: number; units: Record<string, Unit>; numbers: Numbers; turbulent: string | null;
  edges: EdgeInfo[]; geometry_problem: string | null; bounds: [number, number, number, number] | null;
  path: string | null; file: string; dirty: boolean; notes: string[]; version: string; examples: Named[]; templates: Named[]; has_mesh: boolean; has_results: boolean;
}
/** One edit (crates/flow-core/src/doc.rs `Op`). */
export type Op =
  | { op: "set_name"; name: string } | { op: "set_notes"; notes: string } | { op: "set_units"; units: "SI" | "US" } | { op: "set_grid"; grid: number }
  | { op: "add_shape"; name: string; hole: boolean; geom: Geom; edges?: string[] } | { op: "set_geom"; id: number; geom: Geom } | { op: "set_solid"; id: number; solid: Solid | null } | { op: "set_shape"; id: number; name: string; hole: boolean }
  | { op: "arc_through"; shape: number; edge: number; through: Pt } | { op: "round_corner"; shape: number; corner: number; radius: number }
  | { op: "move_shape"; id: number; dx: number; dy: number } | { op: "remove_shape"; id: number } | { op: "name_edge"; shape: number; edge: number; name: string }
  | { op: "set_fluid"; fluid: Fluid } | { op: "set_physics"; physics: Physics } | { op: "set_turbulence"; turbulence: Turbulence } | { op: "set_boundary"; boundary: Boundary } | { op: "remove_boundary"; id: number } | { op: "wall_the_rest" }
  | { op: "set_mesh"; mesh: MeshSettings } | { op: "set_solver"; solver: SolverSettings } | { op: "set_monitors"; monitors: Monitor[] } | { op: "set_probes"; probes: Probe[] }
  | { op: "set_lines"; lines: Line[] } | { op: "set_formulas"; formulas: FieldFormula[] } | { op: "set_seeds"; seeds: Seed[] } | { op: "set_view"; view: View } | { op: "replace"; model: Model }
  | { op: "set_params"; params: Param[]; uses: Use[] } | { op: "set_sweep"; sweep: Sweep } | { op: "set_three"; three: Three | null } | { op: "set_cap"; end: boolean; boundary?: number; new?: Boundary["kind"] | null };
export interface Options { autosave: number; beta: boolean; theme: string; openLast: boolean; units: "SI" | "US"; snap: boolean; grid: boolean; map: string; paper: string; landscape: boolean; company: string; keepResults: boolean; gmsh?: string; su2?: string; su2Folder?: string; openfoam?: string; openfoamFolder?: string }

/** A number typed by a person: "−" and "," are understood ("1,5" is 1.5, "1,200" is 1200); empty
 * or not a number gives null. */
export const parseNum = (s: string): number | null => {
  let t = s.trim().replace(/[−–]/g, "-").replace(/\s/g, "");
  if (!t) return null;
  if (t.includes(",")) t = t.includes(".") || /^-?\d{1,3}(,\d{3})+$/.test(t) ? t.replace(/,/g, "") : t.replace(",", ".");
  const v = Number(t);
  return Number.isFinite(v) ? v : null;
};

/** Numbers for people: `sig` significant digits, no trailing zeros, a true minus sign. */
export const num = (v: number, sig = 4) => {
  if (!isFinite(v)) return "—";
  if (v === 0) return "0";
  const a = Math.abs(v);
  if (a >= 1e7 || a < 1e-4) return v.toExponential(Math.max(0, sig - 1)).replace(/\.?0+e/, "e").replace("-", "−").replace("e−", "e-");
  return String(+v.toPrecision(sig)).replace("-", "−");
};
