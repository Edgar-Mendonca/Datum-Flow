// The inspector: the values of whatever is selected in the tree or the view. Every change is one
// edit sent to the engine (`act`); the window never works a result out itself.
import { For, Show, Switch, Match, JSX, createSignal, createMemo } from "solid-js";
import { Geom, Pt, Shape, Boundary, Solid, MATERIALS, Fluid, MeshSettings, SolverSettings, TimeSettings, TIME_DEFAULT, Su2Settings, SU2_DEFAULT, OpenFoamSettings, OPENFOAM_DEFAULT, Physics, Target, Monitor, MonitorKind, View, HeatBc, Profile, Viscosity, Layers, Adapt, AdaptCycle, Out, num, invoke, listen } from "./api";
import { out, M, sel, setSel, act, fmt, toU, fromU, ulabel, toast, setTool, tool, pickFor, setPickFor, boundaryOf, shapeOf, edgeInfo, KIND_NAME, sameEdge, snapOn, setSnapOn, opts, saveOpts, setupOpen, setRunning, setOut, say } from "./store";
import { Icon, Num, Pick, Check, Text, Seg, askText, Dialog, Row } from "./ui";
import type { FieldFormula } from "./api";
import { openDialog } from "./store";
import { Help } from "./help";
import { C, cmd, wire } from "./cmds";
import { edgeCount } from "./canvas";
import { running, summary, arrowCount, setArrowCount, reloadSolved } from "./sim";
import { MeshQuality, linePlot, askRange } from "./simui";
import { ThreePanel, Mesh3Quality } from "./view3d";
import { bySu2, byOutside, setExternal, writeSu2Case, saveSu2Log } from "./su2";
import { byOpenFoam, writeOpenFoamCase, saveOpenFoamLog } from "./openfoam";
/** The kind of unit of each field, for showing a range set by hand. */
const FKIND: Record<string, string> = { speed: "speed", u: "speed", v: "speed", pressure: "pressure", temperature: "temp", vorticity: "vorticity", stream: "stream", nut: "kinvisc", nutilde: "kinvisc", walldist: "len" };
/** The kind of unit of a field, the formulas' included. */
const kindOf = (id: string) => (id.startsWith("f:") ? (M().formulas ?? []).find(f => `f:${f.name}` === id)?.kind ?? "" : FKIND[id] ?? "ratio");

const Sec = (p: { t: string; h?: string; children: JSX.Element; tools?: JSX.Element }) => <section class="isec"><h3>{p.t}{p.h && <Help k={p.h} />}<span class="grow" />{p.tools}</h3>{p.children}</section>;
/** A label on the left, a control on the right. */
const F = (p: { l: string; hint?: string; children: JSX.Element }) => <div class="ifield" title={p.hint}><label>{p.l}</label><div>{p.children}</div></div>;
const Note = (p: { children: JSX.Element; kind?: "warn" | "err" | "ok" }) => <p class="inote" classList={{ warn: p.kind === "warn", err: p.kind === "err", ok: p.kind === "ok" }}>{p.children}</p>;

// ---------------------------------------------------------------- model

const ModelCard = () => {
  const n = () => out()!.numbers;
  const sa = () => M().physics.turbulence?.model === "spalart_allmaras";
  return <>
    <Sec t="Model" h="file">
      <F l="Name"><Text value={M().name} set={v => act({ op: "set_name", name: v })} /></F>
      <F l="Units"><Seg options={[["SI", "SI"], ["US", "US"]]} value={M().units} set={v => C.units(v as "SI" | "US")} /></F>
      <F l="Notes"><textarea rows="5" value={M().notes} onChange={e => act({ op: "set_notes", notes: e.currentTarget.value })} placeholder="What this case is, and what to look for." /></F>
    </Sec>
    <Sec t="What kind of flow" h="numbers">
      <table class="tbl facts"><tbody>
        <tr><td>Reynolds number</td><td class="r">{n().speed > 0 ? num(n().re, 3) : "—"}</td></tr>
        <Show when={M().physics.buoyancy}><tr><td>Rayleigh number</td><td class="r">{num(n().ra, 3)}</td></tr></Show>
        <tr><td>Prandtl number</td><td class="r">{num(n().pr, 3)}</td></tr>
        <tr><td>Reference speed</td><td class="r">{fmt("speed", n().speed)}</td></tr>
        <tr><td>Reference length</td><td class="r">{fmt("len", n().length)}</td></tr>
        <Show when={M().physics.heat}><tr><td>Temperature difference</td><td class="r">{fmt("dtemp", n().dt)}</td></tr></Show>
      </tbody></table>
      <Show when={sa()} fallback={<>
        <Show when={out()!.turbulent}><Note kind="warn">{out()!.turbulent}</Note></Show>
        <Show when={!out()!.turbulent && n().speed > 0}><Note kind="ok">{n().through ? "Flow through the region" : "A closed region"}: laminar at this Reynolds number.</Note></Show>
      </>}><Note kind="ok">Solved as turbulent flow with the Spalart–Allmaras model (Physics › Turbulence).</Note></Show>
    </Sec>
  </>;
};

// ---------------------------------------------------------------- geometry

const GeometryCard = () => (
  <>
    <Sec t="Geometry" h="draw" tools={<button class="btn sm" onClick={() => C.fit()}>Fit</button>}>
      <Show when={out()!.geometry_problem && M().shapes.length}><Note kind="err">{out()!.geometry_problem}</Note></Show>
      <Show when={out()!.bounds}>{b => <F l="Size"><span class="ro">{fmt("len", b()[2] - b()[0])} × {fmt("len", b()[3] - b()[1])}</span></F>}</Show>
      <F l="Grid step" hint="Points you click or drag land on the grid while Snap is on."><Num kind="len" value={M().grid} set={v => act({ op: "set_grid", grid: v })} min={1e-9} /></F>
      <F l="Snap"><Check label="Snap to the grid" value={snapOn()} set={v => { setSnapOn(v); saveOpts({ ...opts(), snap: v }); }} /></F>
    </Sec>
    <Sec t="3D shape" h="three" tools={<button class="btn sm" data-three-open onClick={() => setSel({ kind: "three" })}>Set…</button>}>
      <p class="muted">{M().three ? (M().three!.sweep.type === "extrude" ? `Extruded ${fmt("len", (M().three!.sweep as { depth: number }).depth)}` : `Revolved ${num((M().three!.sweep as { angle: number }).angle * 180 / Math.PI, 4)}° about ${(M().three!.sweep as { axis: string }).axis === "x" ? "a line along x" : "a line along y"}`) + ": meshed and solved in 3D (Mesh › 3D Mesh, Solve › Solve)." : "2D only. Geometry › Extrude or Revolve makes a 3D shape of the drawing."}</p>
    </Sec>
    <Sec t="Shapes">
      <For each={M().shapes} fallback={<p class="muted">Nothing drawn yet. Use Geometry › Rectangle, Circle or Polygon, or a template.</p>}>{s =>
        <button class="irow" onClick={() => setSel({ kind: "shape", id: s.id })}><Icon n={s.geom.type === "circle" ? "circle" : "poly"} /><span>{s.name}</span><small>{s.hole ? "cut out" : "adds"}</small></button>}</For>
    </Sec>
  </>
);

/** A polygon that is a rectangle with sides along the axes: [x0, y0, x1, y1]. */
const asRect = (g: Geom): [number, number, number, number] | null => {
  if (g.type !== "poly" || g.pts.length !== 4 || g.bulge.some(b => b)) return null;
  const xs = [...new Set(g.pts.map(p => p[0]))], ys = [...new Set(g.pts.map(p => p[1]))];
  if (xs.length !== 2 || ys.length !== 2) return null;
  const [a, b, c, d] = g.pts;
  if (!((a[1] === b[1] && b[0] === c[0] && c[1] === d[1] && d[0] === a[0]) || (a[0] === b[0] && b[1] === c[1] && c[0] === d[0] && d[1] === a[1]))) return null;
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
};
const rectGeom = (x0: number, y0: number, x1: number, y1: number): Geom => ({ type: "poly", pts: [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], bulge: [0, 0, 0, 0] });

const ShapeCard = (p: { s: Shape }) => {
  const s = () => p.s, g = () => p.s.geom;
  const setGeom = (geom: Geom) => act({ op: "set_geom", id: s().id, geom });
  const r = createMemo(() => asRect(g()));
  const edges = () => out()!.edges.filter(e => e.shape === s().id);
  const setPt = (i: number, k: 0 | 1, v: number) => { const gg = g(); if (gg.type === "poly") setGeom({ ...gg, pts: gg.pts.map((q, j) => (j === i ? (k === 0 ? [v, q[1]] : [q[0], v]) as Pt : q)) }); };
  const setBulge = (i: number, v: number) => { const gg = g(); if (gg.type === "poly") setGeom({ ...gg, bulge: gg.pts.map((_, j) => (j === i ? v : gg.bulge[j] ?? 0)) }); };
  const addPt = (i: number) => { const gg = g(); if (gg.type !== "poly") return; const a = gg.pts[i], b = gg.pts[(i + 1) % gg.pts.length]; const pts = [...gg.pts]; pts.splice(i + 1, 0, [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]); const bulge = gg.pts.map((_, j) => gg.bulge[j] ?? 0); bulge[i] = 0; bulge.splice(i + 1, 0, 0); setGeom({ type: "poly", pts, bulge }); };
  const delPt = (i: number) => { const gg = g(); if (gg.type !== "poly") return; if (gg.pts.length <= 3) return toast("A polygon needs at least three corners."); setGeom({ type: "poly", pts: gg.pts.filter((_, j) => j !== i), bulge: gg.pts.map((_, j) => gg.bulge[j] ?? 0).filter((_, j) => j !== i) }); };
  return <>
    <Sec t="Shape" h="edit" tools={<button class="btn sm" title="Delete this shape (Del)" onClick={() => act({ op: "remove_shape", id: s().id })}>Delete</button>}>
      <F l="Name"><Text value={s().name} set={v => act({ op: "set_shape", id: s().id, name: v, hole: s().hole })} /></F>
      <F l="Role" hint="Add: part of the flow region. Subtract: a body cut out of it. Solid: a part heat conducts through and nothing flows in (a wall, a fin, a heater)."><Seg options={[["add", "Add"], ["sub", "Subtract"], ["solid", "Solid"]]} value={s().solid ? "solid" : s().hole ? "sub" : "add"} set={async v => {
        if (v === "solid") { const [material, k, rho, cp] = MATERIALS[1]; await act({ op: "set_solid", id: s().id, solid: { material, k, rho, cp } }); return; }
        if (s().solid) await act({ op: "set_solid", id: s().id, solid: null });
        act({ op: "set_shape", id: s().id, name: s().name, hole: v === "sub" });
      }} /></F>
    </Sec>
    <Show when={s().solid}>{sol => {
      const put = (x: Partial<Solid>) => act({ op: "set_solid", id: s().id, solid: { ...sol(), ...x } });
      return <Sec t="Solid" h="solids">
        <F l="Material"><Pick value={MATERIALS.some(m => m[0] === sol().material) ? sol().material : "custom"} options={[...MATERIALS.map(m => [m[0], m[0]] as [string, string]), ["custom", "Your own values"]]} set={v => { const m = MATERIALS.find(x => x[0] === v); if (m) put({ material: m[0], k: m[1], rho: m[2], cp: m[3] }); else put({ material: "Custom" }); }} /></F>
        <F l="Conductivity"><Num kind="cond" value={sol().k} min={1e-9} set={v => put({ k: v, material: "Custom" })} /></F>
        <F l="Density"><Num kind="density" value={sol().rho} min={1e-9} set={v => put({ rho: v, material: "Custom" })} /></F>
        <F l="Specific heat"><Num kind="cp" value={sol().cp} min={1e-9} set={v => put({ cp: v, material: "Custom" })} /></F>
        <Show when={!M().physics.heat}><Note kind="warn">Heat is off: the solid is only a body the flow goes round. Turn heat on (Physics) to work out the temperature through it.</Note></Show>
        <p class="muted">Rounded handbook values at about 300 K: check them against your material's data sheet.</p>
      </Sec>;
    }}</Show>
    <Switch>
      <Match when={g().type === "circle" && (g() as Extract<Geom, { type: "circle" }>)}>{c => (
        <Sec t="Circle">
          <F l="Centre x"><Num kind="len" value={c().c[0]} set={v => setGeom({ ...c(), c: [v, c().c[1]] })} /></F>
          <F l="Centre y"><Num kind="len" value={c().c[1]} set={v => setGeom({ ...c(), c: [c().c[0], v] })} /></F>
          <F l="Radius"><Num kind="len" value={c().r} min={1e-12} set={v => setGeom({ ...c(), r: v })} /></F>
          <F l="Diameter"><Num kind="len" value={2 * c().r} min={1e-12} set={v => setGeom({ ...c(), r: v / 2 })} /></F>
        </Sec>)}</Match>
      <Match when={r()}>{b => (
        <Sec t="Rectangle">
          <F l="Left x"><Num kind="len" value={b()[0]} set={v => setGeom(rectGeom(v, b()[1], v + (b()[2] - b()[0]), b()[3]))} /></F>
          <F l="Bottom y"><Num kind="len" value={b()[1]} set={v => setGeom(rectGeom(b()[0], v, b()[2], v + (b()[3] - b()[1])))} /></F>
          <F l="Width"><Num kind="len" value={b()[2] - b()[0]} min={1e-12} set={v => setGeom(rectGeom(b()[0], b()[1], b()[0] + v, b()[3]))} /></F>
          <F l="Height"><Num kind="len" value={b()[3] - b()[1]} min={1e-12} set={v => setGeom(rectGeom(b()[0], b()[1], b()[2], b()[1] + v))} /></F>
        </Sec>)}</Match>
    </Switch>
    <Show when={g().type === "poly" && (g() as Extract<Geom, { type: "poly" }>)}>{pg => (
      <Sec t="Corners" h="draw">
        <table class="tbl pts"><thead><tr><th>#</th><th>x ({ulabel("len")})</th><th>y ({ulabel("len")})</th><th title="The side from this corner to the next: 0 straight, 1 a half circle to the left, −1 to the right">Arc</th><th /></tr></thead>
          <tbody><For each={pg().pts}>{(q, i) => <tr>
            <td class="muted">{i() + 1}</td>
            <td><Num kind="len" value={q[0]} set={v => setPt(i(), 0, v)} /></td>
            <td><Num kind="len" value={q[1]} set={v => setPt(i(), 1, v)} /></td>
            <td><Num value={pg().bulge[i()] ?? 0} set={v => setBulge(i(), v)} sig={4} title="Bulge of the side to the next corner" /></td>
            <td class="acts"><button title="Add a corner after this one" onClick={() => addPt(i())}>+</button><button title="Remove this corner" onClick={() => delPt(i())}>×</button></td>
          </tr>}</For></tbody></table>
      </Sec>)}</Show>
    <Sec t="Edges" h="boundaries">
      <table class="tbl"><thead><tr><th>Name</th><th>Length</th><th>Boundary</th></tr></thead>
        <tbody><For each={edges()}>{e => <tr class="link" classList={{ sel: sel().kind === "edge" && sameEdge(sel() as any, e) }} onClick={() => setSel({ kind: "edge", shape: e.shape, edge: e.edge })}>
          <td><input value={s().edges[e.edge] ?? ""} placeholder={e.name} onClick={ev => ev.stopPropagation()} onChange={ev => act({ op: "name_edge", shape: e.shape, edge: e.edge, name: ev.currentTarget.value })} /></td>
          <td class="r">{fmt("len", e.length, 3)}</td>
          <td classList={{ late: !e.boundary }}>{e.boundary ? boundaryOf(e.boundary)?.name : "none"}</td></tr>}</For></tbody></table>
    </Sec>
  </>;
};

const EdgeCard = (p: { shape: number; edge: number }) => {
  const s = () => shapeOf(p.shape)!, info = () => edgeInfo(p)!;
  const g = () => s().geom;
  const put = (id: number) => {
    const ref = { shape: p.shape, edge: p.edge }, cur = info().boundary ? boundaryOf(info().boundary) : undefined;
    if (id === 0) { if (cur) act({ op: "set_boundary", boundary: { ...cur, edges: cur.edges.filter(x => !sameEdge(x, ref)) } }); return; }
    const b = boundaryOf(id); if (b) act({ op: "set_boundary", boundary: { ...b, edges: [...b.edges.filter(x => !sameEdge(x, ref)), ref] } });
  };
  return <Show when={s() && info()}>
    <Sec t="Edge" h="boundaries" tools={<button class="btn sm" onClick={() => setSel({ kind: "shape", id: p.shape })}>Its shape</button>}>
      <F l="Name"><Text value={s().edges[p.edge] ?? ""} placeholder={info().name} set={v => act({ op: "name_edge", shape: p.shape, edge: p.edge, name: v })} /></F>
      <F l="Of"><span class="ro">{s().name}{edgeCount(g()) > 1 ? ` · side ${p.edge + 1}` : ""}</span></F>
      <F l="Length"><span class="ro">{fmt("len", info().length)}</span></F>
      <Show when={g().type === "poly"}><F l="Arc" hint="0 straight; 1 a half circle to the left of the side; 0.414 a quarter circle; negative bulges to the right.">
        <Num value={(g() as Extract<Geom, { type: "poly" }>).bulge[p.edge] ?? 0} sig={4} set={v => { const gg = g() as Extract<Geom, { type: "poly" }>; act({ op: "set_geom", id: p.shape, geom: { ...gg, bulge: gg.pts.map((_, j) => (j === p.edge ? v : gg.bulge[j] ?? 0)) } }); }} /></F></Show>
      <F l="Boundary"><select onChange={e => put(+e.currentTarget.value)}>
        <option value="0" selected={!info().boundary}>None yet</option>
        <For each={M().boundaries}>{b => <option value={b.id} selected={b.id === info().boundary}>{b.name} ({KIND_NAME[b.kind.type]})</option>}</For></select></F>
      <Show when={!info().boundary}><Note kind="warn">This edge has no boundary. Pick one above, or add one under Physics › Boundaries.</Note></Show>
      <Show when={info().boundary}><p><button class="btn sm" onClick={() => setSel({ kind: "boundary", id: info().boundary })}>Open its boundary</button></p></Show>
    </Sec>
  </Show>;
};

// ---------------------------------------------------------------- fluid and physics

const PRESETS: [string, string][] = [["water", "Water"], ["air", "Air"], ["oil", "Light oil (ISO VG 10)"], ["custom", "Custom"]];
const FluidCard = () => {
  const f = () => M().fluid, custom = () => f().preset === "custom";
  const load = async (preset: string, t: number) => {
    if (preset === "custom") return act({ op: "set_fluid", fluid: { ...f(), preset: "custom", name: f().preset === "custom" ? f().name : `${f().name} (edited)`, source: "Values typed by the user.", mu_follows_t: false } });
    // The viscosity law and whether it follows the temperature are the user's: kept across presets.
    try { act({ op: "set_fluid", fluid: { ...(await invoke<Fluid>("fluid_preset", { name: preset, t })), viscosity: f().viscosity, mu_follows_t: f().mu_follows_t } }); } catch (e) { toast(String(e)); }
  };
  const put = (k: keyof Fluid, v: number) => act({ op: "set_fluid", fluid: { ...f(), [k]: v } });
  const visc = (): Viscosity => f().viscosity ?? { type: "newtonian" };
  const setVisc = (v: Viscosity) => act({ op: "set_fluid", fluid: { ...f(), viscosity: v, mu_follows_t: v.type === "newtonian" ? f().mu_follows_t : false } });
  const P = (p: { l: string; k: "rho" | "mu" | "k" | "cp" | "beta"; kind: string }) => <F l={p.l}><Num kind={p.kind} value={f()[p.k]} disabled={!custom()} set={v => put(p.k, v)} /></F>;
  return <>
    <Sec t="Fluid" h="fluid">
      <F l="Fluid"><select onChange={e => load(e.currentTarget.value, f().at)}><For each={PRESETS}>{([k, l]) => <option value={k} selected={k === f().preset}>{l}</option>}</For></select></F>
      <Show when={custom()}><F l="Name"><Text value={f().name} set={v => act({ op: "set_fluid", fluid: { ...f(), name: v } })} /></F></Show>
      <Show when={!custom()}><F l="At temperature" hint="The properties are taken at this temperature and stay constant during a solve."><Num kind="temp" value={f().at} set={v => load(f().preset, v)} /></F></Show>
    </Sec>
    <Sec t="Properties">
      <P l="Density" k="rho" kind="density" />
      <Show when={visc().type === "newtonian"}><P l="Viscosity" k="mu" kind="viscosity" /></Show>
      <P l="Conductivity" k="k" kind="cond" />
      <P l="Specific heat" k="cp" kind="cp" />
      <P l="Expansion" k="beta" kind="expansion" />
      <Show when={!custom()}><p><button class="btn sm" onClick={() => load("custom", f().at)}>Edit the values</button></p></Show>
      <table class="tbl facts"><tbody>
        <Show when={visc().type === "newtonian"}><tr><td>Kinematic viscosity</td><td class="r">{fmt("kinvisc", f().mu / f().rho)}</td></tr></Show>
        <tr><td>Thermal diffusivity</td><td class="r">{fmt("kinvisc", f().k / (f().rho * f().cp))}</td></tr>
        <Show when={visc().type === "newtonian"}><tr><td>Prandtl number</td><td class="r">{num(out()!.numbers.pr, 3)}</td></tr></Show>
      </tbody></table>
    </Sec>
    <Sec t="Viscosity" h="viscosity">
      <F l="Behaviour" hint="Newtonian: one viscosity. Power law: thins (n < 1) or thickens (n > 1) as it is sheared. Carreau: like a power law, levelling off at μ₀ when barely sheared and μ∞ when sheared hard."><Pick options={[["newtonian", "Newtonian"], ["power_law", "Power law"], ["carreau", "Carreau"]]} value={visc().type} set={v => setVisc(v === "power_law" ? { type: "power_law", k: f().mu, n: 0.8 } : v === "carreau" ? { type: "carreau", mu0: f().mu * 10, mu_inf: f().mu, lambda: 1, n: 0.5 } : { type: "newtonian" })} /></F>
      <Show when={visc().type === "power_law" && (visc() as Extract<Viscosity, { type: "power_law" }>)}>{v => <>
        <F l="K (Pa·sⁿ)" hint="The consistency: the viscosity at a shear rate of 1/s."><Num value={v().k} min={0} set={x => setVisc({ ...v(), k: x })} /></F>
        <F l="n" hint="The power-law index, 0.1 to 2: below 1 shear-thinning (paints, blood, polymer melts), above 1 shear-thickening."><Num value={v().n} min={0.1} set={x => setVisc({ ...v(), n: x })} /></F>
      </>}</Show>
      <Show when={visc().type === "carreau" && (visc() as Extract<Viscosity, { type: "carreau" }>)}>{v => <>
        <F l="μ₀" hint="The viscosity when barely sheared."><Num kind="viscosity" value={v().mu0} min={0} set={x => setVisc({ ...v(), mu0: x })} /></F>
        <F l="μ∞" hint="The viscosity when sheared hard."><Num kind="viscosity" value={v().mu_inf} min={0} set={x => setVisc({ ...v(), mu_inf: x })} /></F>
        <F l="λ" hint="The time constant: the shear rate where thinning starts is about 1/λ."><Num kind="time" value={v().lambda} min={0} set={x => setVisc({ ...v(), lambda: x })} /></F>
        <F l="n" hint="The index, 0.1 to 2."><Num value={v().n} min={0.1} set={x => setVisc({ ...v(), n: x })} /></F>
      </>}</Show>
      <Show when={!custom() && visc().type === "newtonian"}>
        <F l="With temperature" hint="With Heat on, the viscosity follows the local temperature from the fluid's own table, instead of staying at its value at the temperature above. It matters for liquids: water's viscosity halves between 20 °C and 50 °C."><Check label="Viscosity follows the temperature" value={!!f().mu_follows_t} set={v => act({ op: "set_fluid", fluid: { ...f(), mu_follows_t: v } })} /></F>
        <Show when={f().mu_follows_t && !M().physics.heat}><Note kind="warn">Turn Heat on (Physics) for the viscosity to follow the temperature.</Note></Show>
      </Show>
    </Sec>
    <Sec t="Source"><p class="src">{f().source}</p></Sec>
  </>;
};

const PhysicsCard = () => {
  const p = () => M().physics, put = (x: Partial<Physics>) => act({ op: "set_physics", physics: { ...p(), ...x } });
  const turb = () => p().turbulence ?? { model: "laminar" as const, inlet_ratio: 3 };
  return <>
    <Sec t="Heat" h="heat">
      <F l="Heat"><Check label="Solve the temperature" value={p().heat} set={v => C.heat(v)} /></F>
      <F l="Buoyancy"><Check label="Warm fluid rises" value={p().buoyancy} set={v => C.buoyancy(v)} /></F>
      <Show when={p().heat}><F l="Reference temp." hint="The temperature at which the fluid neither rises nor sinks; also where the solve starts."><Num kind="temp" value={p().t_ref} set={v => put({ t_ref: v })} /></F></Show>
      <Show when={p().heat && !M().boundaries.some(b => b.heat.type !== "insulated")}><Note kind="warn">Heat is on, but no boundary has a temperature or a heat flux yet.</Note></Show>
    </Sec>
    <Sec t="Gravity">
      <F l="Gravity x"><Num kind="accel" value={p().gravity[0]} set={v => put({ gravity: [v, p().gravity[1]] })} /></F>
      <F l="Gravity y"><Num kind="accel" value={p().gravity[1]} set={v => put({ gravity: [p().gravity[0], v] })} /></F>
      <p class="muted">Gravity only acts through buoyancy: without it the pressure shown is the pressure that moves the fluid.</p>
    </Sec>
    <Sec t="Turbulence" h="turbulence">
      <F l="Model" hint="Laminar: no turbulence model. Spalart–Allmaras: one equation for the eddy viscosity, for steady, fully turbulent flow along walls (boundary layers, channels, pipes of plane section)."><Seg options={[["laminar", "Laminar"], ["spalart_allmaras", "Spalart–Allmaras"]]} value={turb().model} set={v => C.turbulence(v as "laminar" | "spalart_allmaras")} /></F>
      <Show when={turb().model === "spalart_allmaras"}>
        <F l="Inlet ν̃/ν" hint="The model's variable ν̃ in the flow coming in, as a multiple of the fluid's kinematic viscosity: 3 to 5 is the usual choice for fully turbulent flow. Walls hold ν̃ = 0; outlets let it out."><Num kind="ratio" value={turb().inlet_ratio} min={0} set={v => act({ op: "set_turbulence", turbulence: { ...turb(), inlet_ratio: v } })} /></F>
        <p class="muted">The model needs fine cells at the walls: turn on Mesh › Boundary layers with the first layer thin enough for y⁺ about 1 (the setup check estimates it).</p>
      </Show>
    </Sec>
    <Sec t="Shape of the model" h="axisymmetric">
      <F l="Axisymmetric" hint="For round bodies (pipes, nozzles, valves): draw the half section above the x-axis, which is the axis; y is the radius. Flow rates, forces and heat flows are then for the whole round body."><Check label="Round, about the x-axis" value={!!p().axisymmetric} set={v => put({ axisymmetric: v })} /></F>
    </Sec>
    <Sec t="Reference" h="numbers">
      <F l="Length" hint="The length the Reynolds and Rayleigh numbers are built on. 0: automatic (the inlet's width — its diameter for a round pipe — or the region's smaller side)."><Num kind="len" value={p().length} min={0} set={v => put({ length: v })} /></F>
      <Show when={!p().axisymmetric}><F l="Depth" hint="How deep the 2D model is into the page, for flow rates, forces and heat flows."><Num kind="len" value={p().depth} min={1e-9} set={v => put({ depth: v })} /></F></Show>
      <p class="muted">Automatic length now: {fmt("len", out()!.numbers.length)}.</p>
    </Sec>
  </>;
};

// ---------------------------------------------------------------- boundaries

const BoundariesCard = () => {
  const free = () => out()!.edges.filter(e => !e.boundary && !e.interface);
  return <>
    <Sec t="Boundaries" h="boundaries">
      <div class="ibtns"><button class="btn sm" onClick={C.inlet}><Icon n="inlet" />Inlet</button><button class="btn sm" onClick={C.outlet}><Icon n="outlet" />Outlet</button><button class="btn sm" onClick={C.pressureInlet}><Icon n="inlet" />Pressure inlet</button><button class="btn sm" onClick={C.wall}><Icon n="wall" />Wall</button><button class="btn sm" onClick={C.symmetry}><Icon n="sym" />Symmetry</button></div>
      <For each={M().boundaries} fallback={<p class="muted">No boundaries yet. Add an inlet, an outlet and walls, then click the edges each applies to.</p>}>{b =>
        <button class="irow" classList={{ bad: !b.edges.length }} onClick={() => setSel({ kind: "boundary", id: b.id })}><Icon n={b.kind.type === "inlet" || b.kind.type === "pressure_inlet" ? "inlet" : b.kind.type === "outlet" ? "outlet" : b.kind.type === "symmetry" || b.kind.type === "periodic" ? "sym" : "wall"} /><span>{b.name}</span><small>{KIND_NAME[b.kind.type]} · {b.edges.length} edge{b.edges.length === 1 ? "" : "s"}</small></button>}</For>
    </Sec>
    <Sec t="Edges without a boundary">
      <Show when={free().length} fallback={<Note kind="ok">Every edge has a boundary.</Note>}>
        <Note kind="warn">{free().length} edge{free().length > 1 ? "s have" : " has"} no boundary yet. They are drawn dashed in red.</Note>
        <For each={free().slice(0, 12)}>{e => <button class="irow" onClick={() => setSel({ kind: "edge", shape: e.shape, edge: e.edge })}><Icon n="point" /><span>{e.name}</span><small>{fmt("len", e.length, 3)}</small></button>}</For>
        <p><button class="btn sm" onClick={C.wallRest}>Wall the rest</button></p>
      </Show>
    </Sec>
  </>;
};

/** The length of a boundary's edges (m). */
const edgeLen = (b: Boundary) => b.edges.reduce((s, e) => s + (edgeInfo(e)?.length ?? 0), 0);

const BoundaryCard = (p: { b: Boundary }) => {
  const b = () => p.b, put = (x: Partial<Boundary>) => act({ op: "set_boundary", boundary: { ...b(), ...x } });
  const k = () => b().kind, h = () => b().heat;
  const others = () => M().boundaries.filter(x => x.id !== b().id);
  const setKind = (t: string) => {
    if (t === "periodic" && !others().length) return toast("A periodic boundary repeats another one: add the boundary on the opposite edge first.");
    put({ kind: t === "inlet" ? { type: "inlet", speed: 1, profile: "uniform" } : t === "outlet" ? { type: "outlet", pressure: 0 } : t === "pressure_inlet" ? { type: "pressure_inlet", pressure: 0 } : t === "wall" ? { type: "wall", u: [0, 0] } : t === "periodic" ? { type: "periodic", partner: others()[0].id, pressure_drop: 0 } : { type: "symmetry" } });
  };
  /** Rows of "s, speed" typed or pasted, s from 0 to 1 along the edge, speeds in the shown unit. */
  const parseTable = (s: string): Pt[] | null => {
    const rows = s.split(/\r?\n/).map(l => l.split(/[\t;, ]+/).filter(x => x).map(Number)).filter(r => r.length);
    return rows.length >= 2 && rows.every(r => r.length === 2 && r.every(isFinite)) ? rows.map(r => [r[0], fromU("speed", r[1])] as Pt) : null;
  };
  const picking = () => tool() === "pick" && pickFor() === b().id;
  return <>
    <Sec t="Boundary" h="boundaries" tools={<button class="btn sm" title="Delete this boundary (Del)" onClick={() => act({ op: "remove_boundary", id: b().id })}>Delete</button>}>
      <F l="Name"><Text value={b().name} set={v => put({ name: v })} /></F>
      <F l="Kind"><select onChange={e => setKind(e.currentTarget.value)}><For each={Object.entries(KIND_NAME)}>{([key, l]) => <option value={key} selected={key === k().type}>{l}</option>}</For></select></F>
      <Switch>
        <Match when={k().type === "inlet" && (k() as Extract<Boundary["kind"], { type: "inlet" }>)}>{x => <>
          <F l="Profile" hint="Uniform: the same speed across the inlet. Developed: a parabola between two walls. Formula or table: the speed at each place across the inlet."><Pick options={[["uniform", "Uniform"], ["parabolic", "Fully developed"], ...(M().three || x().profile === "duct" ? [["duct", "Developed in a duct (3D)"]] as [string, string][] : []), ["formula", "By formula"], ["table", "By table"]]} value={x().profile} set={v => put({ kind: { ...x(), profile: v as Profile, formula: v === "formula" && !x().formula ? `6 * ${num(x().speed, 6)} * s * (1 - s)` : x().formula, table: v === "table" && !(x().table ?? []).length ? [[0, x().speed], [1, x().speed]] : x().table } })} /></F>
          <Show when={x().profile === "uniform" || x().profile === "parabolic" || x().profile === "duct"}>
            <F l="Given by" hint="A mean speed, or the flow rate through the inlet (per the model's depth)."><Seg options={[["speed", "Speed"], ["rate", "Flow rate"]]} value={x().rate == null ? "speed" : "rate"} set={v => put({ kind: { ...x(), rate: v === "rate" ? x().speed * (M().physics.axisymmetric ? Math.PI * Math.pow(edgeLen(b()) || 1, 2) : (edgeLen(b()) || 1) * M().physics.depth) : null } })} /></F>
            <Show when={x().rate == null} fallback={<F l="Flow rate"><Num kind="flow" value={x().rate ?? 0} min={0} set={v => put({ kind: { ...x(), rate: v } })} /></F>}>
              <F l="Mean speed"><Num kind="speed" value={x().speed} min={0} set={v => put({ kind: { ...x(), speed: v } })} /></F>
            </Show>
          </Show>
          <Show when={x().profile === "formula"}>
            <F l="Speed (SI)" hint="The speed into the region in m/s, written with s (0 to 1 along the edge, from its start), x and y (m), t (s: the time, when solving in time; 0 when steady), numbers and the model's parameters, e.g. 6 * U * s * (1 - s), or 6 * s * (1 - s) * sin(pi * t / 8) for an inflow that rises and falls."><Text value={x().formula ?? ""} set={v => put({ kind: { ...x(), formula: v } })} /></F>
          </Show>
          <Show when={x().profile === "table"}>
            <F l={`Table (s, ${ulabel("speed")})`} hint="One row per line: the place along the edge (0 to 1 from its start) and the speed there. Paste from a spreadsheet; the speed is straight between rows.">
              <textarea class="itable" rows={5} value={(x().table ?? []).map(r => `${num(r[0], 6)}\t${num(toU("speed", r[1]), 6)}`).join("\n")} onChange={e => { const v = parseTable(e.currentTarget.value); if (!v) { e.currentTarget.value = (x().table ?? []).map(r => `${r[0]}\t${toU("speed", r[1])}`).join("\n"); return toast("Type two numbers on each line: the place (0 to 1) and the speed."); } put({ kind: { ...x(), table: v } }); }} />
            </F>
          </Show>
        </>}</Match>
        <Match when={k().type === "outlet" && (k() as Extract<Boundary["kind"], { type: "outlet" }>)}>{x =>
          <F l="Pressure" hint="Relative pressure at the outlet; every pressure shown is measured from it."><Num kind="pressure" value={x().pressure} set={v => put({ kind: { ...x(), pressure: v } })} /></F>}</Match>
        <Match when={k().type === "pressure_inlet" && (k() as Extract<Boundary["kind"], { type: "pressure_inlet" }>)}>{x =>
          <F l="Pressure" hint="The pressure held on the inlet. The flow it drives depends on the rest of the model: an outlet at a lower pressure, the walls."><Num kind="pressure" value={x().pressure} set={v => put({ kind: { ...x(), pressure: v } })} /></F>}</Match>
        <Match when={k().type === "periodic" && (k() as Extract<Boundary["kind"], { type: "periodic" }>)}>{x => <>
          <F l="Repeats" hint="The boundary on the opposite edge: the flow leaving through one comes back in through the other (a repeating section). Both edges must be straight, the same length, one a shifted copy of the other."><select onChange={e => put({ kind: { ...x(), partner: +e.currentTarget.value } })}><For each={others()}>{o => <option value={o.id} selected={o.id === x().partner}>{o.name}</option>}</For></select></F>
          <F l="Pressure drop" hint="How much lower the pressure is here than on the edge it repeats: what drives the flow through a repeating section."><Num kind="pressure" value={x().pressure_drop} set={v => put({ kind: { ...x(), pressure_drop: v } })} /></F>
        </>}</Match>
        <Match when={k().type === "wall" && (k() as Extract<Boundary["kind"], { type: "wall" }>)}>{x => <>
          <F l="Wall speed x" hint="Zero for a fixed wall. A moving wall (a lid, a belt) drags the fluid along."><Num kind="speed" value={x().u[0]} set={v => put({ kind: { ...x(), u: [v, x().u[1]] } })} /></F>
          <F l="Wall speed y"><Num kind="speed" value={x().u[1]} set={v => put({ kind: { ...x(), u: [x().u[0], v] } })} /></F>
        </>}</Match>
        <Match when={k().type === "symmetry"}><p class="muted">No flow crosses this line and the fluid slides along it freely: a symmetry line, or a wall without friction. It may slope or curve.</p></Match>
      </Switch>
    </Sec>
    <Show when={M().physics.heat} fallback={<Show when={h().type !== "insulated"}><Sec t="Heat"><Note kind="warn">This boundary has a {h().type === "temperature" ? "temperature" : h().type === "convective" ? "heat-transfer coefficient" : "heat flux"}, but Heat is off (Physics › Heat).</Note><p><button class="btn sm" onClick={() => put({ heat: { type: "insulated" } })}>Remove it</button> <button class="btn sm" onClick={() => C.heat(true)}>Turn Heat on</button></p></Sec></Show>}>
      <Sec t="Heat" h="heat">
        <F l="Heat"><select onChange={e => { const t = e.currentTarget.value; put({ heat: t === "temperature" ? { type: "temperature", t: M().physics.t_ref } : t === "flux" ? { type: "flux", q: 0 } : t === "convective" ? { type: "convective", h: 10, t_inf: M().physics.t_ref } : { type: "insulated" } }); }}>
          <option value="insulated" selected={h().type === "insulated"}>{k().type === "outlet" ? "Leaves with the flow" : "Insulated"}</option><option value="temperature" selected={h().type === "temperature"}>Temperature</option><option value="flux" selected={h().type === "flux"}>Heat flux</option><option value="convective" selected={h().type === "convective"}>To the outside (h, T∞)</option></select></F>
        <Show when={h().type === "convective" && (h() as Extract<HeatBc, { type: "convective" }>)}>{c => <>
          <F l="h" hint="The heat-transfer coefficient to the outside: heat leaves at h × (T − T∞) per area."><Num kind="htc" value={c().h} min={0} set={v => put({ heat: { ...c(), h: v } })} /></F>
          <F l="T∞" hint="The temperature outside."><Num kind="temp" value={c().t_inf} set={v => put({ heat: { ...c(), t_inf: v } })} /></F>
        </>}</Show>
        <Show when={h().type === "temperature"}><F l="Temperature"><Num kind="temp" value={(h() as { t: number }).t} set={v => put({ heat: { type: "temperature", t: v } })} /></F></Show>
        <Show when={h().type === "flux"}><F l="Heat flux" hint="Heat entering the fluid through this boundary; negative leaves."><Num kind="flux" value={(h() as { q: number }).q} set={v => put({ heat: { type: "flux", q: v } })} /></F></Show>
      </Sec>
    </Show>
    <Sec t="Edges" tools={<button class="btn sm" classList={{ pri: picking() }} onClick={() => { if (picking()) { setTool("select"); setPickFor(null); } else { setPickFor(b().id); setTool("pick"); } }}>{picking() ? "Done" : "Pick edges"}</button>}>
      <For each={b().edges} fallback={<Note kind="warn">No edges yet: press Pick edges, then click them in the view.</Note>}>{e =>
        <div class="irow"><Icon n="point" /><span onClick={() => setSel({ kind: "edge", shape: e.shape, edge: e.edge })}>{edgeInfo(e)?.name ?? "edge"}</span><small>{fmt("len", edgeInfo(e)?.length ?? 0, 3)}</small>
          <button class="x" title="Take this edge off the boundary" onClick={() => put({ edges: b().edges.filter(x => !sameEdge(x, e)) })}>×</button></div>}</For>
    </Sec>
  </>;
};

// ---------------------------------------------------------------- mesh and solver

/** A slider for a share between 0.05 and 1 (1 = no refinement). */
const Share = (p: { value: number; set: (v: number) => void }) => <span class="share"><input type="range" min="5" max="100" step="5" value={Math.round(p.value * 100)} onChange={e => p.set(+e.currentTarget.value / 100)} /><b>{p.value >= 1 ? "off" : `× ${num(p.value, 2)}`}</b></span>;
const MeshCard = () => {
  const m = () => M().mesh, put = (x: Partial<MeshSettings>) => act({ op: "set_mesh", mesh: { ...m(), ...x } });
  const ly = (): Layers => m().layers ?? { count: 0, first: 0, growth: 1.2 };
  // The slider runs from 1/200 to 1/5 of the region's larger side, on a log scale.
  const side = () => { const b = out()!.bounds; return b ? Math.max(b[2] - b[0], b[3] - b[1]) : 1; };
  const lo = () => side() / 200, hi = () => side() / 5;
  const pos = () => (m().size > 0 ? Math.round(100 * Math.log(Math.min(hi(), Math.max(lo(), m().size)) / lo()) / Math.log(hi() / lo())) : 50);
  const fromPos = (v: number) => { const s = lo() * Math.pow(hi() / lo(), v / 100); return +s.toPrecision(2); };
  const [kind, setKind] = createSignal<"edge" | "point" | "box">("edge");
  const addLocal = () => {
    const b = out()!.bounds ?? [0, 0, 1, 1], size = (m().size || side() / 25) / 4, s0 = sel();
    const at: Target | null = kind() === "edge" ? (s0.kind === "edge" ? { type: "edge", shape: s0.shape, edge: s0.edge } : null) : kind() === "point" ? { type: "point", x: (b[0] + b[2]) / 2, y: (b[1] + b[3]) / 2 } : { type: "box", x0: b[0] + (b[2] - b[0]) * 0.4, y0: b[1] + (b[3] - b[1]) * 0.4, x1: b[0] + (b[2] - b[0]) * 0.6, y1: b[1] + (b[3] - b[1]) * 0.6 };
    if (!at) return toast("Select an edge in the view first, then add its local size.");
    put({ refine: [...m().refine, { at, size: +size.toPrecision(2) }] });
  };
  const setR = (i: number, at: Target, size: number) => put({ refine: m().refine.map((r, j) => (j === i ? { at, size } : r)) });
  return <>
    <Sec t="Mesh size" h="meshsize" tools={<button class="btn sm pri" onClick={() => cmd("mesh")}>Generate</button>}>
      <F l="Size"><Check label="Automatic" value={m().size === 0} set={v => put({ size: v ? 0 : fromPos(50) })} /></F>
      <Show when={m().size > 0}>
        <F l="Element size"><Num kind="len" value={m().size} min={1e-12} set={v => put({ size: v })} /></F>
        <div class="slider"><span>fine</span><input type="range" min="0" max="100" value={pos()} onChange={e => put({ size: fromPos(+e.currentTarget.value) })} /><span>coarse</span></div>
      </Show>
    </Sec>
    <Sec t="Refine where the flow changes" h="meshsize">
      <F l="At walls" hint="Element size at walls as a share of the general size."><Share value={m().wall} set={v => put({ wall: v })} /></F>
      <F l="At corners" hint="Element size at sharp inside corners, where the flow turns hardest."><Share value={m().corner} set={v => put({ corner: v })} /></F>
      <F l="In the wake" hint="Element size behind bodies in the flow."><Share value={m().wake} set={v => put({ wake: v })} /></F>
      <F l="Growth" hint="How fast elements grow away from a refined place: size gained per distance."><Num value={m().growth} min={0.02} sig={3} set={v => put({ growth: v })} /></F>
      <F l="Smallest angle" hint="The mesher aims for no angle below this (degrees)."><Num value={m().min_angle} min={5} sig={3} set={v => put({ min_angle: v })} /></F>
    </Sec>
    <Sec t="Local sizes" h="meshsize" tools={<><select class="mini" onChange={e => setKind(e.currentTarget.value as "edge" | "point" | "box")}><option value="edge">On the selected edge</option><option value="point">Near a point</option><option value="box">In a box</option></select><button class="btn sm" onClick={addLocal}>Add</button></>}>
      <For each={m().refine} fallback={<p class="muted">None. A local size makes the mesh finer on one edge, near a point or in a box.</p>}>{(r, i) => <div class="local">
        <div class="lhead"><b>{r.at.type === "edge" ? (edgeInfo(r.at)?.name ?? "Edge (gone)") : r.at.type === "point" ? "Near a point" : "In a box"}</b><Num kind="len" value={r.size} min={1e-12} width={70} set={v => setR(i(), r.at, v)} /><button class="x" title="Remove this local size" onClick={() => put({ refine: m().refine.filter((_, j) => j !== i()) })}>×</button></div>
        <Show when={r.at.type === "point" && (r.at as Extract<Target, { type: "point" }>)}>{a => <div class="lxy"><span>x</span><Num kind="len" value={a().x} width={70} set={v => setR(i(), { ...a(), x: v }, r.size)} /><span>y</span><Num kind="len" value={a().y} width={70} set={v => setR(i(), { ...a(), y: v }, r.size)} /></div>}</Show>
        <Show when={r.at.type === "box" && (r.at as Extract<Target, { type: "box" }>)}>{a => <>
          <div class="lxy"><span>x</span><Num kind="len" value={a().x0} width={70} set={v => setR(i(), { ...a(), x0: v }, r.size)} /><span>to</span><Num kind="len" value={a().x1} width={70} set={v => setR(i(), { ...a(), x1: v }, r.size)} /></div>
          <div class="lxy"><span>y</span><Num kind="len" value={a().y0} width={70} set={v => setR(i(), { ...a(), y0: v }, r.size)} /><span>to</span><Num kind="len" value={a().y1} width={70} set={v => setR(i(), { ...a(), y1: v }, r.size)} /></div></>}</Show>
      </div>}</For>
    </Sec>
    <Sec t="Boundary layers" h="layers">
      <F l="Layers" hint="Thin elements stacked along every wall, each thicker than the one before. 0: none."><Num value={ly().count} min={0} sig={2} set={v => put({ layers: { ...ly(), count: Math.max(0, Math.min(30, Math.round(v))) } })} /></F>
      <Show when={ly().count > 0}>
        <F l="First layer" hint="The thickness of the layer on the wall. 0: automatic, a tenth of the element size at the walls."><Num kind="len" value={ly().first} min={0} set={v => put({ layers: { ...ly(), first: v } })} /></F>
        <F l="Growth" hint="Each layer this many times thicker than the one before (1 to 3)."><Num value={ly().growth} min={1} sig={3} set={v => put({ layers: { ...ly(), growth: v } })} /></F>
        <p class="muted">Layers that would fold at a tight corner or meet across a narrow gap are made thinner until they fit.</p>
      </Show>
    </Sec>
    <AdaptSec />
    <MeshQuality />
    <Show when={M().three}><Mesh3Quality /></Show>
  </>;
};

/** Adaptive refinement: the monitor watched, its tolerance, and the run's cycles. */
const AdaptSec = () => {
  const m = () => M().mesh, ad = (): Adapt => m().adapt ?? { monitor: "", tol: 0.002, cycles: 5, max_elements: 60000 };
  const put = (x: Partial<Adapt>) => act({ op: "set_mesh", mesh: { ...m(), adapt: { ...ad(), ...x } } });
  return <Sec t="Adaptive refinement" h="adapt" tools={<button class="btn sm pri" data-adapt disabled={running() || !M().monitors.length} onClick={runAdapt}>Refine</button>}>
    <Show when={M().monitors.length} fallback={<p class="muted">Adaptive refinement refines where the estimated error is largest until a monitor stops changing: add a monitor first (Results › Monitors).</p>}>
      <F l="Watch" hint="The monitor whose value must settle."><select onChange={e => put({ monitor: e.currentTarget.value })}><For each={M().monitors}>{(x, i) => <option value={x.name} selected={x.name === ad().monitor || (!ad().monitor && i() === 0)}>{x.name}</option>}</For></select></F>
      <F l="Tolerance" hint="It stops when the value changes by less than this between two cycles, as a share: 0.002 is 0.2%."><Num value={ad().tol} min={1e-6} sig={3} set={v => put({ tol: v })} /></F>
      <F l="At most" hint="Cycles: each meshes, solves and refines once."><Num value={ad().cycles} min={1} sig={2} set={v => put({ cycles: Math.max(1, Math.min(12, Math.round(v))) })} /></F>
      <F l="Most elements" hint="Refinement stops before a mesh would have more."><Num value={ad().max_elements} min={1000} sig={6} set={v => put({ max_elements: Math.round(v) })} /></F>
      <Show when={adaptRun().length}>
        <table class="tbl facts" data-table="adapt"><thead><tr><th>Cycle</th><th class="r">Elements</th><th class="r">{M().monitors.find(x => x.name === ad().monitor)?.name ?? M().monitors[0]?.name}</th><th class="r">Change</th></tr></thead>
          <tbody><For each={adaptRun()}>{(c, i) => <tr><td>{i() + 1}</td><td class="r">{c.elements}</td><td class="r">{num(c.value, 6)}</td><td class="r">{c.change == null || !isFinite(c.change) ? "—" : `${num(c.change * 100, 2)}%`}</td></tr>}</For></tbody></table>
      </Show>
      <Show when={adaptMsg()}><p class="muted" data-adaptmsg>{adaptMsg()}</p></Show>
      <Show when={(m().adapted ?? []).length}><p><button class="btn sm" onClick={() => act({ op: "set_mesh", mesh: { ...m(), adapted: [] } })}>Clear the refinement</button> <span class="muted small">The mesh is refined at {(m().adapted ?? []).length} places.</span></p></Show>
    </Show>
  </Sec>;
};
const [adaptRun, setAdaptRun] = createSignal<AdaptCycle[]>([]);
const [adaptMsg, setAdaptMsg] = createSignal("");
let adaptWired = false;
const runAdapt = async () => {
  if (!adaptWired) {
    adaptWired = true;
    listen("adapt-progress", (p: { done: AdaptCycle | null; cycle: number; cycles: number }) => { if (p.done) setAdaptRun(r => [...r, p.done!]); setAdaptMsg(`Cycle ${p.cycle + (p.done ? 0 : 1)} of ${p.cycles}…`); });
    listen("adapt-done", (d: { cycles?: AdaptCycle[]; message?: string; error?: string; out: Out }) => {
      setRunning(false);
      if (d.out) setOut(d.out);
      if (d.error) { setAdaptMsg(""); return toast(d.error); }
      setAdaptRun(d.cycles ?? []);
      setAdaptMsg(d.message ?? "");
      say(`Adaptive refinement: ${d.message}`, "info");
      reloadSolved();
    });
  }
  setAdaptRun([]); setAdaptMsg("Cycle 1…"); setRunning(true);
  try { await invoke("adapt_start"); } catch (e) { setRunning(false); setAdaptMsg(""); toast(String(e)); }
};

const SolverCard = () => {
  const s = () => M().solver, put = (x: Partial<SolverSettings>) => act({ op: "set_solver", solver: { ...s(), ...x } });
  const tm = () => s().time ?? TIME_DEFAULT, putT = (x: Partial<TimeSettings>) => put({ time: { ...tm(), ...x } });
  const su = () => s().su2 ?? SU2_DEFAULT, putS = (x: Partial<Su2Settings>) => put({ su2: { ...su(), ...x } });
  const of = () => s().openfoam ?? OPENFOAM_DEFAULT, putO = (x: Partial<OpenFoamSettings>) => put({ openfoam: { ...of(), ...x } });
  return <>
    <Sec t="Solved by" h={byOpenFoam() ? "openfoam" : "su2"}>
      <F l="Solver" hint="Datum Flow's own finite-element solver, or SU2 or OpenFOAM: free finite-volume solvers you install yourself, run as separate programs."><Seg value={s().external ?? "own"} set={v => setExternal(v as "own" | "su2" | "openfoam")} options={[["own", "Datum Flow"], ["su2", "SU2"], ["openfoam", "OpenFOAM"]]} /></F>
      <Show when={!byOutside()}><p class="muted">Datum Flow's own solver: Taylor–Hood finite elements, Newton's method. Choose SU2 or OpenFOAM to solve the same model with another program and compare.</p></Show>
      <Show when={byOpenFoam()}>
        <Note>OpenFOAM is a separate program you install (openfoam.com or openfoam.org; on Windows, in WSL); Datum Flow writes its case, runs its steady solver and reads its answer back onto this mesh. Steady 2D flow without heat. Where it is: File › Options › OpenFOAM.</Note>
        <F l="Iterations" hint="The most iterations of OpenFOAM's steady solver (SIMPLE)."><Num value={of().iterations} min={1} sig={7} set={v => putO({ iterations: Math.round(v) })} /></F>
        <F l="Residual" hint="Converged when the first residual of every equation in an iteration (OpenFOAM's own, normalised) is below this."><Num value={of().residual} min={1e-14} sig={3} set={v => putO({ residual: v })} /></F>
        <F l="Time limit" hint="OpenFOAM is stopped if it runs longer; the answer it last wrote is then shown."><Num value={of().limit} kind="time" min={1} sig={5} set={v => putO({ limit: v })} /></F>
        <div class="ibtns"><button class="btn sm" data-openfoam="case" onClick={writeOpenFoamCase}>Write OpenFOAM case…</button><button class="btn sm" data-openfoam="log" disabled={!summary()?.solver?.startsWith("OpenFOAM")} onClick={saveOpenFoamLog}>OpenFOAM log…</button></div>
      </Show>
      <Show when={bySu2()}>
        <Note>SU2 is a separate program you install (su2code.github.io); Datum Flow writes its case, runs it and reads its answer back onto this mesh. Steady 2D flow without heat. Where it is: File › Options › SU2.</Note>
        <F l="Iterations" hint="The most pseudo-time iterations SU2 may take."><Num value={su().iterations} min={1} sig={7} set={v => putS({ iterations: Math.round(v) })} /></F>
        <F l="Residual drop" hint="Converged when every residual (pressure, both velocities) has fallen by this many powers of ten from its largest."><Num value={su().orders} min={1} sig={3} set={v => putS({ orders: v })} /></F>
        <F l="CFL number" hint="The size of SU2's pseudo-time steps. Larger converges in fewer iterations; lower it if the residuals grow."><Num value={su().cfl} min={1e-3} sig={4} set={v => putS({ cfl: v })} /></F>
        <F l="Time limit" hint="SU2 is stopped if it runs longer; the answer it last wrote is then shown."><Num value={su().limit} kind="time" min={1} sig={5} set={v => putS({ limit: v })} /></F>
        <div class="ibtns"><button class="btn sm" data-su2="case" onClick={writeSu2Case}>Write SU2 case…</button><button class="btn sm" data-su2="log" disabled={!summary()?.solver?.startsWith("SU2")} onClick={saveSu2Log}>SU2 log…</button></div>
      </Show>
    </Sec>
    <Sec t="Time" h="time">
      <F l="Solve"><Seg value={tm().on ? "time" : "steady"} set={v => putT({ on: v === "time" })} options={[["steady", "Steady flow"], ["time", "In time, from rest"]]} /></F>
      <Show when={tm().on} fallback={<p class="muted">The flow that no longer changes. Choose In time to follow it from rest: a start-up, a flow that never settles, vortices shed behind a body.</p>}>
        <F l="End time" hint="The time to reach, from rest at t = 0."><Num value={tm().end} kind="time" min={0} sig={5} set={v => putT({ end: v })} /></F>
        <F l="Steps" hint="Chosen for accuracy: each step as long as its estimated error allows. Fixed: every step the same."><Seg value={tm().adaptive ? "auto" : "fixed"} set={v => putT({ adaptive: v === "auto" })} options={[["auto", "Chosen for accuracy"], ["fixed", "Fixed"]]} /></F>
        <F l={tm().adaptive ? "First step" : "Step"} hint="0 chooses it: a ten-thousandth of the end time to start with (chosen steps), or a two-hundredth (fixed)."><Num value={tm().step} kind="time" min={0} sig={4} set={v => putT({ step: v })} /></F>
 <Show when={tm().adaptive}><F l="Longest step" hint="0: a hundredth of the end time. For a flow that may start to oscillate (vortices shed behind a body), set it well under the period, say a twentieth: long steps damp the oscillation before it can grow."><Num value={tm().max_step} kind="time" min={0} sig={4} set={v => putT({ max_step: v })} /></F></Show>
        <Show when={tm().adaptive}><F l="Accuracy" hint="The error one step may make, as a share of the largest speed (and temperature difference). Smaller is more accurate and takes more steps."><Num value={tm().accuracy} min={1e-7} sig={3} set={v => putT({ accuracy: v })} /></F></Show>
        <F l="Ramp" hint="The inlet speeds, pressures, moving walls and gravity rise smoothly from zero over this time; 0 starts them at once."><Num value={tm().ramp} kind="time" min={0} sig={4} set={v => putT({ ramp: v })} /></F>
        <Show when={M().physics.heat}><F l="Start temperature" hint="The fluid's temperature at t = 0; 0 starts it at the reference temperature. With a ramp, the walls' temperatures and heat fluxes rise from it."><Num value={tm().start_temperature ?? 0} kind={(tm().start_temperature ?? 0) > 0 ? "temp" : ""} min={0} sig={6} set={v => putT({ start_temperature: v })} /></F></Show>
        <F l="Frames" hint="Moments kept for playing the flow back over the view (Results), evenly spaced to the end time; 0 keeps none. They are kept while the model is open."><Num value={tm().frames ?? 50} min={0} sig={4} set={v => putT({ frames: Math.round(v) })} /></F>
        <F l="Most steps"><Num value={tm().max_steps} min={1} sig={7} set={v => putT({ max_steps: Math.round(v) })} /></F>
      </Show>
    </Sec>
    <Show when={!byOutside()}><Sec t="Solver" h="solversettings" tools={<Show when={running()} fallback={<button class="btn sm pri" onClick={() => cmd("solve")}>{summary()?.stopped ? "Resume" : "Solve"}</button>}><button class="btn sm" onClick={() => cmd("stop")}>Stop</button></Show>}>
      <F l="Iterations" hint="The most steps of one solve (each continuation step gets this many)."><Num value={s().max_iter} min={1} sig={5} set={v => put({ max_iter: Math.round(v) })} /></F>
      <F l="Tolerance" hint="Stop when the residual has fallen by this factor."><Num value={s().tol} min={1e-14} sig={3} set={v => put({ tol: v })} /></F>
      <F l="Picard steps" hint="Simple, robust steps before the fast (Newton) steps take over."><Num value={s().picard} min={0} sig={4} set={v => put({ picard: Math.round(v) })} /></F>
      <F l="Continuation" hint="Raise the Reynolds or Rayleigh number step by step from an easy case."><Pick value={s().continuation} set={v => put({ continuation: v as SolverSettings["continuation"] })} options={[["auto", "Only if needed"], ["always", "Always"], ["off", "Never"]]} /></F>
      <F l="Grad-div" hint="Stabilisation weight; 0 is off. It helps strong natural convection."><Num value={s().grad_div} min={0} sig={3} set={v => put({ grad_div: v })} /></F>
      <F l="Stabilisation" hint="Streamline-upwind/Petrov–Galerkin (SUPG): keeps fast flows and sharp temperature fronts free of wiggles on coarser meshes. It leaves exact solutions exact. Plane models only."><Check label="Streamline (SUPG)" value={!!s().supg} set={v => put({ supg: v })} /></F>
      <F l="Linear solver" hint="How the equations of each step are solved. Automatic: directly up to 300 000 unknowns when it fits in memory, iteratively otherwise. Direct (sparse LU): exact, but its memory grows faster than the mesh. Iterative (GMRES): far less memory, slower where the direct one fits; best below Re of a few hundred."><Pick value={s().linear ?? "auto"} set={v => put({ linear: v as SolverSettings["linear"] })} options={[["auto", "Automatic"], ["direct", "Direct (sparse LU)"], ["iterative", "Iterative (GMRES)"]]} /></F>
      <F l="Threads" hint="How many of the computer's cores assemble and solve the equations; 0 uses them all. The answer is the same on any number."><Num value={s().threads ?? 0} min={0} sig={4} set={v => put({ threads: Math.round(v) })} /></F>
    </Sec></Show>
    <Show when={M().physics.turbulence?.model !== "spalart_allmaras"} fallback={<Sec t="Turbulent flow" h="turbulence"><Note kind="ok">The Spalart–Allmaras model is on (Physics › Turbulence): the flow and the model are solved in turn until both settle.</Note></Sec>}>
    <Sec t="Laminar flow only" h="numbers">
      <Show when={out()!.turbulent} fallback={<Note kind="ok">The Reynolds{M().physics.buoyancy ? " and Rayleigh numbers say" : " number says"} this flow should be laminar.</Note>}><Note kind="warn">{out()!.turbulent}</Note></Show>
      <F l="Anyway"><Check label="Solve even if probably turbulent" value={s().allow_turbulent} set={v => put({ allow_turbulent: v })} /></F>
    </Sec>
    </Show>
  </>;
};

// ---------------------------------------------------------------- results setup

const FIELDS: [string, string][] = [["speed", "Speed"], ["pressure", "Pressure"], ["temperature", "Temperature"], ["vorticity", "Vorticity"], ["u", "Velocity x"], ["v", "Velocity y"], ["stream", "Stream function"], ["nut", "Eddy viscosity"], ["nutilde", "Spalart–Allmaras ν̃"], ["walldist", "Wall distance"], ["none", "None"]];
/** The turbulence model's fields (0.2.15): only with the model on. */
export const TURB_FIELDS = ["nut", "nutilde", "walldist"];
const MAPS: [string, string][] = [["viridis", "Viridis"], ["inferno", "Inferno"], ["cividis", "Cividis"], ["diverging", "Blue to red (signed values)"]];
const MON: [MonitorKind["type"], string][] = [["drag", "Drag on"], ["lift", "Lift on"], ["flow_rate", "Flow rate through"], ["pressure_drop", "Pressure drop from"], ["mean_temperature", "Mean temperature at"], ["heat_flow", "Heat flow from"], ["nusselt", "Nusselt number on"], ["heat_stored", "Heat stored in the fluid"]];
/** The kinds of unit a formula's field can be shown in (crates/flow-core/src/model.rs FORMULA_KINDS). */
const FORMULA_KINDS: [string, string][] = [["", "A plain number"], ["speed", "Speed"], ["pressure", "Pressure"], ["temp", "Temperature"], ["dtemp", "Temperature difference"], ["vorticity", "Vorticity"], ["stream", "Stream function"], ["flux", "Heat flux"], ["density", "Density"], ["viscosity", "Viscosity"]];
const FORMULA_VARS = "x, y (m) · u, v, speed (m/s) · p (Pa) · T (K, with heat) · vort (1/s) · rho, mu, cp, k (the fluid) · the parameters. sqrt, abs, sin, cos, exp, ln, min, max, pow, pi; all in SI units.";
/** Add or change a field formula; the engine checks it and says what is wrong. */
export const askFormula = (index: number | null) => openDialog(() => {
  const list = () => M().formulas ?? [];
  const was: FieldFormula = index === null ? { name: `Formula ${list().length + 1}`, expr: "p + 0.5*rho*speed^2", kind: "pressure" } : list()[index];
  const [f, setF] = createSignal<FieldFormula>({ ...was });
  const save = async () => {
    const next = index === null ? [...list(), f()] : list().map((x, j) => (j === index ? f() : x));
    const ok = await act({ op: "set_formulas", formulas: next });
    if (ok) put(f().name);
    return ok;
  };
  const put = (name: string) => { if (out()!.has_results) act({ op: "set_view", view: { ...M().view, field: `f:${name}` } }); };
  return <Dialog title={index === null ? "A field from a formula" : `Change ${was.name}`} okText={index === null ? "Add" : "OK"} ok={save} help="formulas">
    <div class="form">
      <Row label="Name"><input data-formula="name" value={f().name} onInput={e => setF({ ...f(), name: e.currentTarget.value })} /></Row>
      <Row label="Formula"><input data-formula="expr" class="mono" value={f().expr} onInput={e => setF({ ...f(), expr: e.currentTarget.value })} /></Row>
      <Row label="Shown as"><Pick value={f().kind} set={k => setF({ ...f(), kind: k })} options={FORMULA_KINDS} /></Row>
    </div>
    <p class="muted">{FORMULA_VARS}</p>
    <p class="muted">For example total pressure p + 0.5*rho*speed^2, the pressure coefficient (p − p₀)/(0.5 ρ U²) with parameters, or a local Reynolds number rho*speed*0.01/mu.</p>
  </Dialog>;
});

wire("formula", () => askFormula(null));

const ResultsCard = () => {
  const v = () => M().view, put = (x: Partial<View>) => act({ op: "set_view", view: { ...v(), ...x } });
  const [kind, setKind] = createSignal<MonitorKind["type"]>("drag");
  const [bid, setBid] = createSignal(0), [bid2, setBid2] = createSignal(0);
  const add = () => {
    if (kind() === "heat_stored") return act({ op: "set_monitors", monitors: [...M().monitors, { name: "Heat stored in the fluid", kind: { type: "heat_stored" } }] });
    const first = M().boundaries[0]?.id ?? 0, a = bid() || first, b2 = bid2() || M().boundaries[1]?.id || first;
    if (!a) return toast("Add a boundary first: monitors watch a value on a boundary.");
    const k = kind(), name = (id: number) => boundaryOf(id)?.name ?? "";
    const mk: Monitor = k === "pressure_drop" ? { name: `Pressure drop, ${name(a)} to ${name(b2)}`, kind: { type: k, from: a, to: b2 } } : { name: `${MON.find(x => x[0] === k)![1]} ${name(a)}`, kind: { type: k, boundary: a } as MonitorKind };
    act({ op: "set_monitors", monitors: [...M().monitors, mk] });
  };
  return <>
    <Sec t="Results" h="resultsfield">
      <Show when={!out()!.has_results}><Note>Not solved yet: Solve › Solve meshes and solves. What you choose here is kept with the model.</Note></Show>
      <F l="Colour by"><Pick value={v().field} set={x => put({ field: x })} options={[...FIELDS.filter(f => (f[0] !== "temperature" || M().physics.heat) && (!TURB_FIELDS.includes(f[0]) || M().physics.turbulence?.model === "spalart_allmaras")).slice(0, -1), ...(M().formulas ?? []).map(f => [`f:${f.name}`, f.name] as [string, string]), FIELDS[FIELDS.length - 1]]} /></F>
      <F l="Colour map" hint="Viridis, Inferno and Cividis read evenly from low to high, also in grey print and for colour-blind readers."><Pick value={v().map} set={x => put({ map: x })} options={MAPS} /></F>
      <F l="Bands" hint="Steps of colour instead of a smooth shade; 0 is smooth."><Num value={v().bands} min={0} sig={3} set={x => put({ bands: Math.round(x) })} /></F>
      <F l="Range" hint="Automatic follows the field; a range set by hand is kept with the model, so several models can be compared in the same colours."><div class="irange"><span>{v().ranges?.[v().field] ? `${fmt(kindOf(v().field), v().ranges![v().field][0], 4)} to ${fmt(kindOf(v().field), v().ranges![v().field][1], 4)}` : "Automatic"}</span>
        <button class="btn sm" disabled={!out()!.has_results} onClick={askRange}>Set…</button><Show when={v().ranges?.[v().field]}><button class="btn sm" onClick={() => { const r = { ...v().ranges }; delete r[v().field]; put({ ranges: r }); }}>Auto</button></Show></div></F>
      <F l="Show"><div class="checks"><Check label="Streamlines" value={v().streamlines} set={x => put({ streamlines: x })} /><Check label="Arrows" value={v().arrows} set={x => put({ arrows: x })} /><Check label="Particle paths" value={v().paths !== false} set={x => put({ paths: x })} /><Check label="Mesh" value={v().mesh} set={x => put({ mesh: x })} /></div></F>
      <Show when={v().arrows}><F l="Arrows" hint="About how many arrows are drawn over the region."><div class="slider"><span>few</span><input type="range" min="100" max="3000" step="100" value={arrowCount()} onChange={e => setArrowCount(+e.currentTarget.value)} /><span>many</span></div></F></Show>
      <Show when={out()!.has_results}><div class="ibtns"><button class="btn sm" onClick={() => cmd("values")}>Values…</button><button class="btn sm" onClick={() => cmd("probe")}>Probe</button><button class="btn sm" onClick={() => cmd("lineplot")}>Line plot</button><button class="btn sm" onClick={() => cmd("seedline")}>Seed line</button></div></Show>
    </Sec>
    <Sec t="Fields from formulas" h="formulas">
      <For each={M().formulas ?? []} fallback={<p class="muted">None. A formula makes a new field from the solved ones, such as total pressure p + 0.5*rho*speed^2; colour by it like any field.</p>}>{(f, i) =>
        <div class="irow" data-formula-row={f.name}><Icon n="formula" /><span title="Double-click to change" onDblClick={() => askFormula(i())}>{f.name}</span><small class="mono">{f.expr}</small>
          <Show when={out()!.has_results}><button class="btn sm" onClick={() => put({ field: `f:${f.name}` })}>Show</button></Show>
          <button class="x" title="Remove this formula" onClick={() => act({ op: "set_formulas", formulas: (M().formulas ?? []).filter((_, j) => j !== i()) })}>×</button></div>}</For>
      <div class="ibtns"><button class="btn sm" data-addformula onClick={() => askFormula(null)}>Add a formula…</button></div>
    </Sec>
    <Sec t="Monitors" h="values">
      <For each={M().monitors} fallback={<p class="muted">None. A monitor is a number watched while solving and listed with the results.</p>}>{(m, i) =>
        <div class="irow"><Icon n="monitor" /><span>{m.name}</span><button class="x" title="Remove this monitor" onClick={() => act({ op: "set_monitors", monitors: M().monitors.filter((_, j) => j !== i()) })}>×</button></div>}</For>
      <div class="madd"><select onChange={e => setKind(e.currentTarget.value as MonitorKind["type"])}><For each={MON}>{([k, l]) => <option value={k}>{l}</option>}</For></select>
        <Show when={kind() !== "heat_stored"}><select onChange={e => setBid(+e.currentTarget.value)}><For each={M().boundaries}>{b => <option value={b.id}>{b.name}</option>}</For></select></Show>
        <Show when={kind() === "pressure_drop"}><span>to</span><select onChange={e => setBid2(+e.currentTarget.value)}><For each={M().boundaries}>{(b, i) => <option value={b.id} selected={i() === 1}>{b.name}</option>}</For></select></Show>
        <button class="btn sm" onClick={add}>Add</button></div>
    </Sec>
    <Sec t="Probes and lines" h="probes">
      <For each={M().probes}>{(pr, i) => <div class="irow"><Icon n="probe" /><span title="Double-click to rename" onDblClick={async () => { const n = await askText("Rename the probe", "Name", pr.name); if (n !== null) act({ op: "set_probes", probes: M().probes.map((q, j) => (j === i() ? { ...q, name: n } : q)) }); }}>{pr.name || `Probe ${i() + 1}`}</span><small>{num(toU("len", pr.x), 4)}, {num(toU("len", pr.y), 4)}{M().three ? `, ${num(toU("len", pr.z ?? 0), 4)}` : ""} {ulabel("len")}</small><Show when={M().three}><button class="btn sm" data-probe-z title="The probe's place across the drawing's plane (z), for the 3D flow" onClick={async () => { const v = await askText("Probe in 3D", `z (${ulabel("len")})`, String(num(toU("len", pr.z ?? 0), 6))); if (v !== null && isFinite(+v)) act({ op: "set_probes", probes: M().probes.map((q, j) => (j === i() ? { ...q, z: fromU("len", +v) } : q)) }); }}>z…</button></Show><button class="x" title="Remove this probe" onClick={() => act({ op: "set_probes", probes: M().probes.filter((_, j) => j !== i()) })}>×</button></div>}</For>
      <For each={M().lines}>{(l, i) => <div class="irow"><Icon n="lineplot" /><span title="Click to plot; double-click to rename" onClick={() => out()!.has_results && linePlot(i())} onDblClick={async () => { const n = await askText("Rename the line", "Name", l.name); if (n !== null) act({ op: "set_lines", lines: M().lines.map((q, j) => (j === i() ? { ...q, name: n } : q)) }); }}>{l.name || `Line ${i() + 1}`}</span><small>{l.n} points</small><Show when={out()!.has_results}><button class="btn sm" onClick={() => linePlot(i())}>Plot</button></Show><button class="x" title="Remove this line" onClick={() => act({ op: "set_lines", lines: M().lines.filter((_, j) => j !== i()) })}>×</button></div>}</For>
      <For each={M().seeds ?? []}>{(l, i) => {
        const seeds = () => M().seeds ?? [];
        return <div class="irow" data-seed-row={i()}><Icon n="paths" /><span title="Double-click to rename" onDblClick={async () => { const n = await askText("Rename the seed line", "Name", l.name); if (n !== null) act({ op: "set_seeds", seeds: seeds().map((q, j) => (j === i() ? { ...q, name: n } : q)) }); }}>{l.name || `Seed line ${i() + 1}`}</span>
          <Num value={l.n} min={1} sig={3} width={44} title="How many particles start along it (1 to 200)" set={x => act({ op: "set_seeds", seeds: seeds().map((q, j) => (j === i() ? { ...q, n: Math.round(x) } : q)) })} /><small>particles</small>
          <button class="x" title="Remove this seed line" onClick={() => act({ op: "set_seeds", seeds: seeds().filter((_, j) => j !== i()) })}>×</button></div>;
      }}</For>
      <Show when={!M().probes.length && !M().lines.length && !(M().seeds ?? []).length}><p class="muted">None yet. Results › Probe, Line Plot and Seed Line place them in the view.</p></Show>
    </Sec>
  </>;
};

// ---------------------------------------------------------------- the panel

export const Inspector = () => {
  const s = sel;
  return (
    <aside class="insp">
      <header><b>Properties</b><Help k="inspector" /><Show when={setupOpen()}><span class="grow" /><button class="btn sm" title="Back to the Setup steps" onClick={() => setSel({ kind: "model" })}>Back to Setup</button></Show></header>
      <div class="ibody">
        <Switch fallback={<ModelCard />}>
          <Match when={s().kind === "geometry"}><GeometryCard /></Match>
          <Match when={s().kind === "shape" && shapeOf((s() as { id: number }).id)}>{x => <ShapeCard s={x()} />}</Match>
          <Match when={s().kind === "edge" && (s() as { shape: number; edge: number })}>{x => <EdgeCard shape={x().shape} edge={x().edge} />}</Match>
          <Match when={s().kind === "fluid"}><FluidCard /></Match>
          <Match when={s().kind === "physics"}><PhysicsCard /></Match>
          <Match when={s().kind === "boundaries"}><BoundariesCard /></Match>
          <Match when={s().kind === "boundary" && boundaryOf((s() as { id: number }).id)}>{x => <BoundaryCard b={x()} />}</Match>
          <Match when={s().kind === "mesh"}><MeshCard /></Match>
          <Match when={s().kind === "three"}><ThreePanel Sec={Sec} F={F} Num={Num} Seg={Seg} Pick={Pick} Check={Check} Text={Text} /></Match>
          <Match when={s().kind === "solver"}><SolverCard /></Match>
          <Match when={s().kind === "results"}><ResultsCard /></Match>
        </Switch>
      </div>
    </aside>
  );
};
export { fromU };
