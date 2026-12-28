// The 3D shape and its mesh (0.2.11): Extrude and Revolve of the drawing as edits, the 3D mesh made
// by the engine (Flow's own mesher or Gmsh) or read from a file, and the 3D view that shows it.
// The view follows Datum Mesh's: turn with the left button, pan with the right (or Shift), zoom
// with the wheel, faces coloured by boundary or by element quality, element edges on or off. It
// is drawn on a 2D canvas (faces painted back to front), so it needs no graphics card. The window
// never works out the mesh: it draws what the engine sends.
import { For, Show, createEffect, createSignal, on, onCleanup, onMount } from "solid-js";
import { Mesh3View, Three, Sweep3, Field3, BcKind, num } from "./api";
import { out, M, act, call, toast, say, setSel, setTab, fmt, themeTick, opts, saveOpts, running, ulabel, toU } from "./store";
import { lut, fieldRange } from "./draw";
import { ui as simHooks, NodalField } from "./sim";
import { askPick } from "./ui";
import { Help } from "./help";
import { wire } from "./cmds";

export const [mesh3, setMesh3] = createSignal<Mesh3View | null>(null);
/** The 3D view is shown over the 2D view (which stays mounted underneath). */
export const [show3d, setShow3d] = createSignal(false);
export const [colour3, setColour3] = createSignal<"tags" | "quality" | "field">("tags");
/** The solved field the 3D view is coloured by (0.2.12): on the boundary faces, and on a plane cut through the flow. */
export const [field3, setField3] = createSignal<Field3 | null>(null);
/** The plane cut: axis 0 (x = at), 1 (y = at), 2 (z = at), or −1 for none. */
export const [cut3, setCut3] = createSignal<{ axis: number; at: number }>({ axis: -1, at: 0 });
/** The fields of a 3D solution (crates/flow-post/src/three.rs FIELDS3). */
export const FIELDS3: [string, string][] = [["speed", "Speed"], ["pressure", "Pressure"], ["u", "Velocity x"], ["v", "Velocity y"], ["w", "Velocity z"]];
/** The field shown: the model's view field when it is one of the 3D ones, else speed. */
export const fid3 = () => { const f = out()?.m.view.field; return f && FIELDS3.some(x => x[0] === f) ? f : "speed"; };
/** The model is 3D and solved. */
export const solved3 = () => !!out()?.has_results && !!out()?.m.three;
/** Fetch the coloured field (and the cut) from the engine: the window never works it out. */
export const load3 = async () => {
  if (!solved3()) { setField3(null); return; }
  const c = cut3();
  const f = await call<Field3>("field3", c.axis >= 0 ? { id: fid3(), axis: c.axis, at: c.at } : { id: fid3() });
  setField3(f ?? null);
};
/** Show a plane cut along `axis` (−1: none), through the middle of the mesh the first time. */
export const setCut = (axis: number, at?: number) => {
  const b = mesh3()?.bounds;
  const mid = b && axis >= 0 ? (b[axis] + b[axis + 3]) / 2 : 0;
  setCut3({ axis, at: at ?? (cut3().axis === axis ? cut3().at : mid) });
  if (axis >= 0 && colour3() !== "field" && solved3()) setColour3("field");
};
export const [edges3, setEdges3] = createSignal(true);
/** The camera: turn about the vertical (yaw) and across (pitch), zoom (k, pixels per metre), pan (ox, oy pixels). */
const [cam, setCam] = createSignal({ yaw: -0.55, pitch: 0.42, k: 0, ox: 0, oy: 0 });

const DEFAULT: Omit<Three, "sweep"> = { elements: "auto", mesher: "own", size: 0, layers: 0 };
const three = () => M().three ?? null;
/** Change the 3D shape (one edit, undoable); the 3D mesh made before no longer matches the drawing. */
export const setThree = (t: Three | null) => act({ op: "set_three", three: t });
const side = () => { const b = out()?.bounds; return b ? Math.max(b[2] - b[0], b[3] - b[1]) : 1; };
const round2 = (v: number) => +v.toPrecision(2);

/** Geometry › Extrude: the drawing pushed out of its plane (a depth of a quarter of its size to start). */
export const extrude = async (depth?: number) => {
  if (!out()?.bounds) return toast("Draw the flow region first, then extrude it.");
  const t = three();
  const sweep: Sweep3 = { type: "extrude", depth: depth ?? (t?.sweep.type === "extrude" ? t.sweep.depth : round2(side() / 4)) };
  if (await setThree({ ...DEFAULT, ...(t ?? {}), sweep })) { setSel({ kind: "three" }); }
};
/** Geometry › Revolve: the drawing turned about a line of it (to start: a full turn about its lowest edge's line, y = its bottom). */
export const revolve = async () => {
  const b = out()?.bounds;
  if (!b) return toast("Draw the flow region first, then revolve it.");
  const t = three();
  const sweep: Sweep3 = t?.sweep.type === "revolve" ? t.sweep : { type: "revolve", axis: "x", at: b[1], angle: 2 * Math.PI };
  if (await setThree({ ...DEFAULT, ...(t ?? {}), sweep })) { setSel({ kind: "three" }); }
};
/** Geometry › 2D Only. */
export const flat = async () => { if (three() && (await setThree(null))) { setShow3d(false); } };

/** Mesh › 3D Mesh: the engine meshes the 3D shape. */
export const make3 = async () => {
  if (!out()) return;
  if (running()) return toast("A solve is running: stop it before meshing.");
  if (!three()) return toast("The model is 2D: choose Geometry › Extrude or Revolve first, or import a 3D mesh (Mesh › Import Mesh).");
  say(three()!.mesher === "gmsh" ? "Meshing in 3D with Gmsh (a separate program)…" : "Meshing in 3D…");
  const v = await call<Mesh3View>("mesh3");
  if (!v) return;
  shown(v);
  const r = v.report;
  toast(`3D mesh ready: ${r.elements.toLocaleString()} ${r.kind}, ${r.nodes.toLocaleString()} nodes.`, true);
  say(`3D mesh: ${r.method}.`);
  if (r.choice) say(r.choice, "warn");
};
const shown = (v: Mesh3View) => { setMesh3(v); setShow3d(true); setSel({ kind: "three" }); setTab("mesh"); fit3(); };
/** Mesh › Import Mesh: a .msh (Gmsh, ASCII) or .inp file, after asking its length unit. */
export const importMesh = async () => {
  const unit = await askPick("Import a 3D mesh", "One unit of the file is", [["1", "a metre"], ["0.001", "a millimetre"], ["0.01", "a centimetre"], ["0.0254", "an inch"]], "1", "Choose File…",
    "Gmsh .msh files (ASCII, format 2.2 or 4.1) and .inp files: tetrahedra (4 or 10 nodes) and bricks (8, 20 or 27 nodes). Linear elements are made quadratic with straight sides; each named surface becomes a boundary tag. The mesh is kept while you work, not in the .dflow file.");
  if (unit === null) return;
  const v = await call<Mesh3View | null>("import_mesh", { scale: +unit, path: null });
  if (!v) return;
  shown(v);
  toast(`Read ${v.imported}: ${v.report.elements.toLocaleString()} ${v.report.kind}.`, true);
  say(`3D mesh: ${v.report.method}.`);
};
/** Mesh › Export .msh. */
export const exportMsh = async () => {
  if (!mesh3()) return toast("There is no 3D mesh: make one first (Mesh › 3D Mesh).");
  const text = await call<string>("export_text", { what: "msh" });
  if (text === undefined) return;
  const p = await call<string | null>("save_file", { name: `${M().name}.msh`, data: text });
  if (p) toast(`Saved ${p}`, true);
};
/** The 3D mesh the engine holds for this model (after an edit, an undo or opening a model). */
export const reload3 = async () => {
  const v = await call<Mesh3View | null>("mesh3_view");
  setMesh3(v ?? null);
  if (!v) setShow3d(false);
};

// ---------------------------------------------------------------- the view
const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim() || "#888";
/** A tag's colour: the 2D view's colours by boundary kind; the caps light; named faces by turn. */
const NAMED = ["#5B8DEF", "#E0A040", "#59B37C", "#B66BD6", "#D9675E", "#4FB3BF", "#A3A847", "#8A8FA3"];
export const tagColour = (i: number) => {
  const t = mesh3()?.tags[i];
  if (!t) return "#999";
  if (t.kind === "start" || t.kind === "end") return css("--sel2");
  if (t.kind === "named") return NAMED[i % NAMED.length];
  if (!t.boundary) return css("--crit");
  return t.bc === "inlet" || t.bc === "pressure_inlet" ? css("--blue") : t.bc === "outlet" ? css("--amber") : t.bc === "symmetry" ? css("--green") : t.bc === "periodic" ? css("--sky") : css("--muted");
};
/** Quality colours by scaled Jacobian, as the 2D view's angle bands: good, fair, poor, bad. */
export const QUALITY3: [string, string, number][] = [["0.6 or more", "#5DA86B", 0.6], ["0.3 to 0.6", "#E3B341", 0.3], ["0 to 0.3", "#E07B39", 0], ["inverted", "#C83E3E", -Infinity]];
const parse = (c: string): [number, number, number] => {
  const m = c.match(/^#([0-9a-f]{6})$/i);
  if (m) { const n = parseInt(m[1], 16); return [n >> 16, (n >> 8) & 255, n & 255]; }
  const r = c.match(/(\d+)\D+(\d+)\D+(\d+)/);
  return r ? [+r[1], +r[2], +r[3]] : [150, 150, 150];
};

/** Turn a point of the model into the view: rotated, then the depth (towards the viewer, larger nearer). */
const rot = (x: number, y: number, z: number, yaw: number, pitch: number): [number, number, number] => {
  const c = Math.cos(yaw), s = Math.sin(yaw), x1 = c * x + s * z, z1 = -s * x + c * z;
  const cp = Math.cos(pitch), sp = Math.sin(pitch);
  return [x1, cp * y - sp * z1, sp * y + cp * z1];
};
let canvasEl: HTMLCanvasElement | undefined;
/** Fit the mesh in the view. */
export const fit3 = () => {
  const v = mesh3(), c = canvasEl;
  if (!v || !c) return;
  const b = v.bounds, r = Math.hypot(b[3] - b[0], b[4] - b[1], b[5] - b[2]) / 2 || 1;
  const w = c.clientWidth || 800, h = c.clientHeight || 500;
  setCam(o => ({ ...o, k: 0.9 * Math.min(w, h - 60) / (2 * r), ox: 0, oy: 0 }));
};

export const View3D = () => {
  let cv!: HTMLCanvasElement;
  const [size, setSize] = createSignal({ w: 800, h: 500 });
  const draw = () => {
    const v = mesh3(); themeTick();
    const ctx = cv?.getContext("2d");
    if (!ctx) return;
    const { w, h } = size(), dpr = window.devicePixelRatio || 1;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = css("--bg2");
    ctx.fillRect(0, 0, w, h);
    if (!v) return;
    const o = cam(), b = v.bounds, mid = [(b[0] + b[3]) / 2, (b[1] + b[4]) / 2, (b[2] + b[5]) / 2];
    const k = o.k || 1, n = v.nodes.length / 3;
    const sx = new Float32Array(n), sy = new Float32Array(n), sz = new Float32Array(n);
    for (let i = 0; i < n; i++) {
      const p = rot(v.nodes[3 * i] - mid[0], v.nodes[3 * i + 1] - mid[1], v.nodes[3 * i + 2] - mid[2], o.yaw, o.pitch);
      sx[i] = w / 2 + o.ox + k * p[0]; sy[i] = h / 2 + o.oy - k * p[1]; sz[i] = p[2];
    }
    // The faces, then (when cut) the triangles of the plane cut, all painted back to front.
    const fv = colour3() === "field" ? field3() : null, cutTris = fv?.slice ? fv.slice.values.length / 3 : 0;
    const ns = fv?.slice ? fv.slice.points.length / 3 : 0, cx = new Float32Array(ns), cy = new Float32Array(ns), cz = new Float32Array(ns);
    for (let i = 0; i < ns; i++) {
      const q = fv!.slice!.points, p = rot(q[3 * i] - mid[0], q[3 * i + 1] - mid[1], q[3 * i + 2] - mid[2], o.yaw, o.pitch);
      cx[i] = w / 2 + o.ox + k * p[0]; cy[i] = h / 2 + o.oy - k * p[1]; cz[i] = p[2];
    }
    const nf = v.tris.length / 3, nt = nf + cutTris, order = new Uint32Array(nt), depth = new Float32Array(nt);
    for (let t = 0; t < nf; t++) { order[t] = t; depth[t] = sz[v.tris[3 * t]] + sz[v.tris[3 * t + 1]] + sz[v.tris[3 * t + 2]]; }
    for (let t = 0; t < cutTris; t++) { order[nf + t] = nf + t; depth[nf + t] = cz[3 * t] + cz[3 * t + 1] + cz[3 * t + 2]; }
    order.sort((a, b2) => depth[a] - depth[b2]);
    const range = fv ? fieldRange(fv as unknown as NodalField, M().view.map) : [0, 1], map = lut(M().view.map, M().view.bands);
    const shadeOf = (f: number): [number, number, number] => { const i = 3 * Math.max(0, Math.min(255, Math.round(255 * (f - range[0]) / ((range[1] - range[0]) || 1)))); return [map[i], map[i + 1], map[i + 2]]; };
    const cols = v.tags.map((_, i) => parse(tagColour(i)));
    const qcols = QUALITY3.map(q => parse(q[1]));
    const line = css("--text"), byQ = colour3() === "quality", withEdges = edges3();
    ctx.lineWidth = 0.6;
    ctx.strokeStyle = line;
    ctx.globalAlpha = 1;
    for (let j = 0; j < nt; j++) {
      const t = order[j];
      if (t >= nf) {
        // A triangle of the cut: its own colour, unshaded, solid.
        const q = 3 * (t - nf), val = (fv!.slice!.values[q] + fv!.slice!.values[q + 1] + fv!.slice!.values[q + 2]) / 3, col = shadeOf(val);
        ctx.globalAlpha = 1;
        ctx.fillStyle = `rgb(${col[0]},${col[1]},${col[2]})`;
        ctx.beginPath(); ctx.moveTo(cx[q], cy[q]); ctx.lineTo(cx[q + 1], cy[q + 1]); ctx.lineTo(cx[q + 2], cy[q + 2]); ctx.closePath();
        ctx.fill(); ctx.strokeStyle = ctx.fillStyle; ctx.lineWidth = 0.5; ctx.stroke();
        continue;
      }
      const a = v.tris[3 * t], bb = v.tris[3 * t + 1], c = v.tris[3 * t + 2];
      // Flat shading by the face's slope to the viewer (either side lit: an open view shows insides).
      const ux = sx[bb] - sx[a], uy = sy[bb] - sy[a], vx = sx[c] - sx[a], vy = sy[c] - sy[a];
      const nz = ux * vy - uy * vx, len = Math.hypot(ux, uy) * Math.hypot(vx, vy) || 1;
      const shade = 0.62 + 0.38 * Math.min(1, Math.abs(nz) / len);
      const base = fv && fv.surface.length ? shadeOf((fv.surface[a] + fv.surface[bb] + fv.surface[c]) / 3) : byQ ? qcols[QUALITY3.findIndex(q => v.tri_q[t] >= q[2])] ?? qcols[3] : cols[v.tri_tag[t]] ?? [150, 150, 150];
      // With a cut shown, the faces are drawn faintly so the cut shows through.
      ctx.globalAlpha = cutTris ? 0.22 : 1;
      ctx.fillStyle = `rgb(${Math.round(base[0] * shade)},${Math.round(base[1] * shade)},${Math.round(base[2] * shade)})`;
      ctx.beginPath(); ctx.moveTo(sx[a], sy[a]); ctx.lineTo(sx[bb], sy[bb]); ctx.lineTo(sx[c], sy[c]); ctx.closePath();
      ctx.fill();
      // A hairline of the same colour closes the seams between neighbouring triangles.
      ctx.strokeStyle = ctx.fillStyle; ctx.lineWidth = 0.5; ctx.stroke();
      const e = v.tri_edges[t];
      if (withEdges && e) {
        ctx.strokeStyle = line; ctx.lineWidth = 0.7; ctx.beginPath();
        if (e & 1) { ctx.moveTo(sx[a], sy[a]); ctx.lineTo(sx[bb], sy[bb]); }
        if (e & 2) { ctx.moveTo(sx[bb], sy[bb]); ctx.lineTo(sx[c], sy[c]); }
        if (e & 4) { ctx.moveTo(sx[c], sy[c]); ctx.lineTo(sx[a], sy[a]); }
        ctx.stroke();
      }
    }
    // The axes, bottom left: x red, y green, z blue (as the drawing's x and y; z out of it).
    const ax = (x: number, y: number, z: number) => rot(x, y, z, o.yaw, o.pitch);
    const O: [number, number] = [36, h - 36];
    for (const [d, col, lab] of [[[1, 0, 0], "#D24545", "x"], [[0, 1, 0], "#3D9A5B", "y"], [[0, 0, 1], "#2F45B5", "z"]] as [[number, number, number], string, string][]) {
      const p = ax(...d);
      ctx.strokeStyle = col; ctx.fillStyle = col; ctx.lineWidth = 2;
      ctx.beginPath(); ctx.moveTo(O[0], O[1]); ctx.lineTo(O[0] + 24 * p[0], O[1] - 24 * p[1]); ctx.stroke();
      ctx.font = "11px 'IBM Plex Mono', monospace"; ctx.fillText(lab, O[0] + 29 * p[0] - 3, O[1] - 29 * p[1] + 4);
    }
    ctx.globalAlpha = 1;
    cv.dataset.drawn = String(nf);
    cv.dataset.cut = String(cutTris);
  };
  createEffect(draw);
  onMount(() => {
    canvasEl = cv;
    const ro = new ResizeObserver(() => {
      const r = cv.getBoundingClientRect(), dpr = window.devicePixelRatio || 1;
      cv.width = Math.max(1, Math.round(r.width * dpr)); cv.height = Math.max(1, Math.round(r.height * dpr));
      setSize({ w: r.width, h: r.height });
      if (!cam().k) fit3();
    });
    ro.observe(cv);
    onCleanup(() => { ro.disconnect(); canvasEl = undefined; });
    if (!cam().k) fit3();
  });
  // Turn with the left button, pan with the right one (or Shift), zoom with the wheel.
  const down = (e: MouseEvent) => {
    e.preventDefault();
    const pan = e.button === 2 || e.shiftKey, x0 = e.clientX, y0 = e.clientY, c0 = cam();
    const move = (ev: MouseEvent) => {
      const dx = ev.clientX - x0, dy = ev.clientY - y0;
      if (pan) setCam({ ...c0, ox: c0.ox + dx, oy: c0.oy + dy });
      else setCam({ ...c0, yaw: c0.yaw + dx * 0.01, pitch: Math.max(-1.55, Math.min(1.55, c0.pitch + dy * 0.01)) });
    };
    const up = () => { removeEventListener("mousemove", move); removeEventListener("mouseup", up); };
    addEventListener("mousemove", move); addEventListener("mouseup", up);
  };
  // Zoom about the pointer: the point under it stays there.
  const wheel = (e: WheelEvent) => {
    e.preventDefault();
    const r = cv.getBoundingClientRect(), f = e.deltaY < 0 ? 1.15 : 1 / 1.15, mx = e.clientX - r.left - r.width / 2, my = e.clientY - r.top - r.height / 2;
    setCam(o => ({ ...o, k: o.k * f, ox: mx - (mx - o.ox) * f, oy: my - (my - o.oy) * f }));
  };
  const view = (yaw: number, pitch: number) => { setCam(o => ({ ...o, yaw, pitch })); fit3(); };
  return (
    <div class="view3d" data-view3d>
      <canvas ref={cv} onMouseDown={down} onWheel={wheel} onDblClick={fit3} onContextMenu={e => e.preventDefault()} />
      <div class="v3bar">
        <button classList={{ on: colour3() === "tags" }} data-colour3="tags" title="Each face in the colour of its boundary (as in the 2D view)" onClick={() => setColour3("tags")}>Boundaries</button>
        <button classList={{ on: colour3() === "quality" }} data-colour3="quality" title="Each face in the colour of its element's scaled Jacobian" onClick={() => setColour3("quality")}>Quality</button>
        <Show when={solved3()}>
          <button classList={{ on: colour3() === "field" }} data-colour3="field" title="Each face, and the cut, in the colour of the solved field" onClick={() => setColour3("field")}>Results</button>
          <select data-field3 title="The field the faces and the cut are coloured by" value={fid3()} onChange={e => { act({ op: "set_view", view: { ...M().view, field: e.currentTarget.value } }); setColour3("field"); }}><For each={FIELDS3}>{f => <option value={f[0]} selected={f[0] === fid3()}>{f[1]}</option>}</For></select>
          <select data-cut3 title="A plane cut through the flow, coloured by the field" onChange={e => setCut(+e.currentTarget.value)}><option value="-1" selected={cut3().axis < 0}>No cut</option><For each={["x", "y", "z"]}>{(a, i) => <option value={i()} selected={cut3().axis === i()}>Cut at {a} =</option>}</For></select>
          <Show when={cut3().axis >= 0 && mesh3()}>{m => { const b = () => m().bounds, ax = () => cut3().axis; return <>
            <input type="range" data-cutpos min={0} max={1000} value={Math.round(1000 * (cut3().at - b()[ax()]) / ((b()[ax() + 3] - b()[ax()]) || 1))} onInput={e => setCut3({ axis: ax(), at: b()[ax()] + (+e.currentTarget.value / 1000) * (b()[ax() + 3] - b()[ax()]) })} title="Move the cut" />
            <span class="v3at" data-cutat>{fmt("len", cut3().at, 3)}</span></>; }}</Show>
        </Show>
        <label class="chk"><input type="checkbox" data-edges3 checked={edges3()} onChange={e => setEdges3(e.currentTarget.checked)} />Edges</label>
        <span class="sep" />
        <button title="Look along z, at the drawing" onClick={() => view(0, 0)}>Front</button>
        <button title="Look down from above" onClick={() => view(0, 1.55)}>Top</button>
        <button title="Turned, to see all three sides" onClick={() => view(-0.55, 0.42)}>Iso</button>
        <button title="Fit the mesh in the view (double-click)" onClick={fit3}>Fit</button>
        <span class="sep" />
        <button data-close3d title="Back to the 2D drawing" onClick={() => setShow3d(false)}>2D view</button>
        <Help k={solved3() ? "results3" : "view3d"} />
      </div>
      <div class="v3leg">
        <Show when={colour3() === "field" && field3()}>{f => <Legend3 f={f()} />}</Show>
        <Show when={colour3() === "quality"}><For each={QUALITY3}>{q => <span><i style={{ background: q[1] }} />{q[0]}</span>}</For></Show>
        <Show when={colour3() === "tags"}>
          <For each={mesh3()?.tags ?? []}>{(t, i) => <span title={`${t.faces} faces, ${fmt("area", t.area, 3)}`}><i style={{ background: tagColour(i()) }} />{t.name}{t.bname && t.bname !== t.name ? ` · ${t.bname}` : ""}{t.kind === "edge" && !t.boundary ? " (no boundary)" : ""}</span>}</For>
        </Show>
      </div>
      <Show when={colour3() === "field" && !solved3()}><div class="v3note warn">Not solved yet: Solve › Solve solves the 3D flow.</div></Show>
      <div class="v3note">{mesh3() ? `${mesh3()!.report.elements.toLocaleString()} ${mesh3()!.report.kind} · ${mesh3()!.report.nodes.toLocaleString()} nodes${mesh3()!.imported ? ` · from ${mesh3()!.imported}` : ""}` : "No 3D mesh yet: Mesh › 3D Mesh."} · drag to turn, right-drag to pan, wheel to zoom</div>
    </div>
  );
};

/** The colour bar of the field shown: its name, unit and range (as the 2D legend's). */
const Legend3 = (p: { f: Field3 }) => {
  let cv!: HTMLCanvasElement;
  const range = () => fieldRange(p.f as unknown as NodalField, M().view.map);
  createEffect(() => {
    const t = lut(M().view.map, M().view.bands), ctx = cv?.getContext("2d");
    if (!ctx) return;
    for (let x = 0; x < cv.width; x++) { const i = 3 * Math.round(255 * x / (cv.width - 1)); ctx.fillStyle = `rgb(${t[i]},${t[i + 1]},${t[i + 2]})`; ctx.fillRect(x, 0, 1, cv.height); }
  });
  return <div class="v3fl" data-legend3><b>{p.f.name} <small>{ulabel(p.f.kind)}</small></b><canvas ref={cv} width="200" height="10" /><div class="v3ft"><span>{num(toU(p.f.kind, range()[0]), 4)}</span><span>{num(toU(p.f.kind, range()[1]), 4)}</span></div>
    <Show when={p.f.slice}><small>Cut: {p.f.slice!.values.length / 3} triangles</small></Show></div>;
};

// ---------------------------------------------------------------- the quality report
const ok = (v: number) => v === 0;
export const Mesh3Quality = () => (
  <Show when={mesh3()} fallback={<section class="isec"><h3>3D mesh<Help k="mesh3" /></h3><p class="muted">No 3D mesh yet. Mesh › 3D Mesh fills the 3D shape with elements and reports how good they are.</p></section>}>{v => {
    const r = () => v().report;
    return <section class="isec squal" data-quality3>
      <h3>3D mesh quality<Help k="mesh3quality" /><span class="grow" /><label class="chk"><input type="checkbox" checked={colour3() === "quality"} onChange={e => { setColour3(e.currentTarget.checked ? "quality" : "tags"); setShow3d(true); }} />Colour by quality</label></h3>
      <table class="sq"><tbody>
        <tr><th>Elements</th><td>{r().elements.toLocaleString()} {r().kind}</td></tr>
        <tr><th>Nodes</th><td>{r().nodes.toLocaleString()} ({r().corners.toLocaleString()} corners)</td></tr>
        <tr><th>Unknowns</th><td title="Three velocities at every node and a pressure at every corner, for 3D flow (0.2.12)">{r().unknowns.toLocaleString()}</td></tr>
        <tr><th>Volume</th><td>{fmt("volume", r().volume, 6)}{r().volume_error != null ? ` (${num(r().volume_error! * 100, 2)}% from the exact ${fmt("volume", r().geometry_volume!, 6)})` : ""}</td></tr>
        <tr><th>Elements folded</th><td classList={{ warn: !ok(r().inverted) }} data-q3="inverted">{r().inverted ? `${r().inverted} (det J not above zero somewhere)` : "none: every Jacobian above zero"}</td></tr>
        <tr><th>Boundary</th><td classList={{ warn: !ok(r().open_edges + r().inward + r().overlaps) }} data-q3="closed">{r().open_edges + r().inward + r().overlaps === 0 ? "closed, every face outward" : `${r().open_edges} open edges, ${r().inward} faces pointing in, ${r().overlaps} faces shared by three`}</td></tr>
        <tr><th>∮ n dA, ∮ x·n dA</th><td title="For a closed surface ∮ n dA = 0 and ∮ x·n dA = 3 × the volume (the divergence theorem)">{num(r().normal_sum, 2)}, {num(r().flux_error, 2)} off 3V</td></tr>
        <Show when={!v().hex}><tr><th>Inner vertices</th><td classList={{ warn: !ok(r().no_inner_vertex) }} data-q3="inner" title="Taylor–Hood P2–P1 is proved stable when every tetrahedron has a corner inside the region">{r().no_inner_vertex ? `${r().no_inner_vertex} tetrahedra have none` : "every tetrahedron has one"}{r().split ? ` (${r().split} split at their centre)` : ""}</td></tr></Show>
        <tr><th>Made in</th><td>{num(v().seconds * 1000, 3)} ms</td></tr>
      </tbody></table>
      <p class="muted">{r().method}.</p>
      <Show when={r().choice}><p class="inote warn" data-choice3>{r().choice}</p></Show>
      <table class="tbl m3"><thead><tr><th>Measure</th><th class="r">Worst</th><th class="r">Mean</th><th class="r">Best</th></tr></thead><tbody>
        <For each={r().metrics}>{m => { const low = m.key === "aspect" || m.key === "max_angle"; return <tr title={m.definition}><td>{m.name}</td><td class="r">{num(low ? m.max : m.min, 3)}</td><td class="r">{num(m.mean, 3)}</td><td class="r">{num(low ? m.min : m.max, 3)}</td></tr>; }}</For>
      </tbody></table>
      <div class="sqbar" title="Elements by their scaled Jacobian">{(() => { const sj = r().metrics.find(m => m.key === "sj")!, cnt = [0, 0, 0, 0]; sj.counts.forEach((c, i) => { const lo = sj.edges[i]; cnt[lo >= 0.6 ? 0 : lo >= 0.2 ? (lo >= 0.4 ? 1 : 2) : lo >= 0 ? 2 : 3] += c; }); return <For each={cnt}>{(c, i) => <i style={{ width: `${100 * c / Math.max(1, r().elements)}%`, background: QUALITY3[i()][1] }} />}</For>; })()}</div>
      <h4>Boundary faces</h4>
      <For each={v().tags}>{(t, i) => <div class="irow"><i class="sw" style={{ background: tagColour(i()) }} /><span>{t.name}{t.bname && t.bname !== t.name ? ` · ${t.bname}` : ""}</span><small>{t.faces} faces · {fmt("area", t.area, 3)}{t.kind === "edge" && !t.boundary ? " · no boundary" : ""}</small></div>}</For>
    </section>;
  }}</Show>
);

// ---------------------------------------------------------------- the 3D shape's properties
const full = () => { const t = three(); return !!t && t.sweep.type === "revolve" && Math.abs(t.sweep.angle - 2 * Math.PI) <= 1e-9; };
const extruded = () => three()?.sweep.type !== "revolve";
const NEW_CAP: [string, string, BcKind][] = [["symmetry", "New symmetry (slip) boundary", { type: "symmetry" }], ["outlet", "New outlet", { type: "outlet", pressure: 0 }], ["inlet", "New inlet (uniform)", { type: "inlet", speed: 0.1, profile: "uniform" }], ["wall", "New moving wall", { type: "wall", u: [0.1, 0] }]];
/** The boundary an end cap takes: a fixed wall (0), one of the model's, or a new one made for it. */
const CapPick = (p: { end: boolean }) => {
  const now = () => (p.end ? three()?.end : three()?.start) ?? 0;
  const pick = (v: string) => {
    const made = NEW_CAP.find(n => `new:${n[0]}` === v);
    act(made ? { op: "set_cap", end: p.end, new: made[2] } : { op: "set_cap", end: p.end, boundary: +v });
  };
  return <select data-cap={p.end ? "end" : "start"} onChange={e => pick(e.currentTarget.value)}>
    <option value="0" selected={now() === 0}>Fixed wall</option>
    <For each={M().boundaries}>{b => <option value={b.id} selected={b.id === now()}>{b.name}</option>}</For>
    <For each={NEW_CAP}>{n => <option value={`new:${n[0]}`}>{n[1]}</option>}</For>
  </select>;
};
export const ThreePanel = (p: { Sec: (q: { t: string; h?: string; children: any; tools?: any }) => any; F: (q: { l: string; hint?: string; children: any }) => any; Num: any; Seg: any; Pick: any; Check: any; Text: any }) => {
  const { Sec, F, Num, Seg, Pick, Check, Text } = p;
  const t = () => three();
  const put = (x: Partial<Three>) => t() && setThree({ ...t()!, ...x });
  const sweep = (x: Partial<Sweep3>) => t() && setThree({ ...t()!, sweep: { ...t()!.sweep, ...x } as Sweep3 });
  return <>
    <Sec t="3D shape" h="three">
      <F l="Shape"><Seg options={[["2d", "2D only"], ["extrude", "Extrude"], ["revolve", "Revolve"]]} value={t()?.sweep.type ?? "2d"} set={(v: string) => (v === "2d" ? flat() : v === "extrude" ? extrude() : revolve())} /></F>
      <Show when={t()?.sweep.type === "extrude" && (t()!.sweep as Extract<Sweep3, { type: "extrude" }>)}>{s =>
        <F l="Depth" hint="How far the drawing is pushed out of its plane (along z)."><Num kind="len" value={s().depth} min={1e-12} set={(v: number) => sweep({ depth: v })} /></F>}</Show>
      <Show when={t()?.sweep.type === "revolve" && (t()!.sweep as Extract<Sweep3, { type: "revolve" }>)}>{s => <>
        <F l="Axis" hint="The line of the drawing it turns about: along x (the line y = position) or along y (x = position)."><Seg options={[["x", "Along x"], ["y", "Along y"]]} value={s().axis} set={(v: string) => sweep({ axis: v as "x" | "y" })} /></F>
        <F l={s().axis === "x" ? "At y" : "At x"} hint="Where the axis is. The region must lie on one side of it (it may touch it)."><Num kind="len" value={s().at} set={(v: number) => sweep({ at: v })} /></F>
        <F l="Angle" hint="How far it turns: up to 360° (a full turn has no end faces)."><Num kind="angle" value={s().angle} min={1e-6} set={(v: number) => sweep({ angle: Math.min(2 * Math.PI, v) })} /></F>
      </>}</Show>
      <Show when={!t()}><p class="muted">A 2D model. Extrude pushes the drawing out of its plane; Revolve turns it about a line. The 2D solve is unchanged; the 3D shape is meshed in Mesh › 3D Mesh.</p></Show>
      <Show when={t()}><p class="muted" data-solve3>Solve › Solve solves the steady 3D flow on the 3D mesh (made first if there is none). Each face swept from an edge takes that edge's boundary; the end caps take theirs, below.</p></Show>
    </Sec>
    <Show when={t() && !full()}>
      <Sec t="End caps" h="caps3">
        <F l={extruded() ? "Back (z = 0)" : "Start of the turn"} hint="Where the sweep starts: the drawing's own plane."><CapPick end={false} /></F>
        <F l={extruded() ? "Front (z = depth)" : "End of the turn"} hint="Where the sweep ends."><CapPick end /></F>
        <p class="muted">A fixed wall unless you choose a boundary. A new boundary made here is listed with the others in Physics and edited there (an inlet on a cap takes a uniform speed).</p>
      </Sec>
    </Show>
    <Show when={t()}>
      <Sec t="3D mesh" h="mesh3" tools={<button class="btn sm pri" data-make3 onClick={make3}>3D Mesh</button>}>
        <F l="Elements" hint="Automatic: 27-node bricks where the region maps or sweeps, else 10-node tetrahedra (it says why)."><Pick value={t()!.elements} set={(v: string) => put({ elements: v as Three["elements"] })} options={[["auto", "Automatic"], ["bricks", "27-node bricks"], ["tets", "10-node tetrahedra"]]} /></F>
        <F l="Mesher" hint="Datum Flow's own (bricks mapped and swept, or the drawing's triangles swept into tetrahedra), or Gmsh, a separate program you install."><Pick value={t()!.mesher} set={(v: string) => put({ mesher: v as Three["mesher"] })} options={[["own", "Datum Flow's own"], ["gmsh", "Gmsh (separate program)"]]} /></F>
        <F l="Size"><Check label="Automatic" value={t()!.size === 0} set={(v: boolean) => put({ size: v ? 0 : round2(side() / 20) })} /></F>
        <Show when={t()!.size > 0}><F l="Element size"><Num kind="len" value={t()!.size} min={1e-12} set={(v: number) => put({ size: v })} /></F></Show>
        <F l="Layers" hint="Elements through the depth or round the turn. 0: from the size."><Num value={t()!.layers} min={0} sig={3} set={(v: number) => put({ layers: Math.max(0, Math.min(400, Math.round(v))) })} /></F>
        <Show when={t()!.mesher === "gmsh"}>
          <F l="Gmsh" hint="Where gmsh is (gmsh.exe on Windows). Empty: looked for on the PATH. Gmsh is free (gmsh.info) and never included with Datum Flow."><Text value={opts().gmsh ?? ""} placeholder="on the PATH" set={(v: string) => saveOpts({ ...opts(), gmsh: v.trim() })} /></F>
        </Show>
      </Sec>
    </Show>
    <Mesh3Quality />
  </>;
};

/** Keep the 3D mesh in step with the engine after every edit, undo or model opened. */
export const initThree = () => {
  // After a 3D solve: the 3D view, coloured by the solved field.
  // The faces of walls are still, so a cut through the middle of the depth shows the flow at once.
  simHooks.solved3 = async () => { await reload3(); if (mesh3()) { setShow3d(true); setColour3("field"); if (cut3().axis < 0) setCut(2); await load3(); setTimeout(fit3, 50); } };
  createEffect(on(() => [out()?.revision, solved3(), fid3(), cut3().axis, cut3().at, out()?.m.three ? 1 : 0], () => { if (solved3()) load3(); else setField3(null); }, { defer: true }));
  wire("extrude", () => extrude()); wire("revolve", revolve); wire("flat", flat); wire("mesh3", make3); wire("import_mesh", importMesh); wire("export_msh", exportMsh);
  wire("view3d", () => (mesh3() ? setShow3d(true) : make3()));
  createEffect(on(() => [out()?.revision, out()?.path, out()?.m.name], () => { if (out() && (mesh3() || show3d())) reload3(); }, { defer: true }));
};
