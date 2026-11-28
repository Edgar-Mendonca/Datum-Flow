// The sketcher (0.1.7, from Datum Mesh's sketch sheet): the flow region drawn as lines, arcs
// and circles held by constraints and dimensions. The engine solves the sketch (flow-sketch);
// this file draws what it sends (in mm) over the 2D view and sends clicks back as commands.
// Dimensions are drawn as dimensions and changed by a double-click on the value; constraints
// show as small marks; Finish turns the closed regions into the model's shapes, with each
// boundary kept on its edges.
import { For, Show, createEffect, createRoot, createSignal, on } from "solid-js";
import { call, loadOut, out, snapOn, toast, toU, fromU, ulabel } from "./store";
import { setLayer, removeLayer, setClickHook, redraw, toScreen, xf, setRegionFill } from "./canvas";
import { num, Pt } from "./api";

/** What the engine sends (sketch mm; angles in radians). */
export interface SkPoint { id: string; at: Pt; fixed: boolean; done: boolean }
export interface SkCurve { id: string; kind: "line" | "circle" | "arc" | "other"; pts: Pt[]; points: string[]; construction: boolean; done: boolean }
export interface SkCons { id: string; kind: string; driven: boolean; value: number | null; on: Pt | null; lines?: Pt[][]; arrows?: [Pt, Pt][]; text?: Pt; label?: string }
export interface SkView { points: SkPoint[]; curves: SkCurve[]; constraints: SkCons[]; status: string; dof: number; failing: string[]; regions: number; undo: boolean; redo: boolean }

export type SkTool = "select" | "line" | "rect" | "circle" | "arc" | "dim";
/** The open sketch, or null when the sketcher is closed. */
export const [sketch, setSketch] = createSignal<SkView | null>(null);
export const sketching = () => sketch() !== null;
export const [skTool, setSkTool] = createSignal<SkTool>("line");
/** Picked points, curves and constraints (by id). */
export const [picks, setPicks] = createSignal<string[]>([]);
/** Points placed so far by the tool being drawn with (mm). */
const [draft, setDraft] = createSignal<Pt[]>([]);
const [cursorMm, setCursorMm] = createSignal<Pt | null>(null);
const [hot, setHot] = createSignal<string | null>(null);
/** A dimension's value being typed: its id and where (screen). */
const [editing, setEditing] = createSignal<{ id: string; x: number; y: number; text: string } | null>(null);

/** mm of sketch per screen pixel. */
const px = () => 1000 / xf().k;
const toM = (p: Pt): Pt => [p[0] / 1000, p[1] / 1000];
const scr = (p: Pt) => toScreen(toM(p));
const isAngle = (c: SkCons) => c.kind === "angle";
/** A dimension's value in the window's units: lengths by the unit system, angles in degrees. */
const shown = (c: SkCons) => (c.value === null ? 0 : isAngle(c) ? (c.value * 180) / Math.PI : toU("len", c.value / 1000));
const valueText = (c: SkCons) => {
  if (c.value === null) return "";
  const v = isAngle(c) ? `${num(shown(c), 4)}°` : `${c.kind === "radius" ? "R" : c.kind === "diameter" ? "⌀" : ""}${num(shown(c), 5)}`;
  return c.driven ? `(${v})` : v;
};
/** The marks constraints are drawn with. */
const MARK: Record<string, string> = { horizontal: "H", vertical: "V", parallel: "∥", perpendicular: "⊥", collinear: "⋯", tangent: "T", equal: "=", concentric: "◎", midpoint: "M", fix: "⚓", point_on: "∘", symmetric: "⇹" };
const NAME: Record<string, string> = { horizontal: "Horizontal", vertical: "Vertical", parallel: "Parallel", perpendicular: "Perpendicular", collinear: "Collinear", tangent: "Tangent", equal: "Equal", concentric: "Concentric", midpoint: "Midpoint", fix: "Fixed", point_on: "On the curve", coincident: "Coincident", symmetric: "Symmetric" };

let busy = false;
/** Send one command; the engine answers with the sketch as it now is. */
export const skRun = async (cmd: object) => {
  const v = await call<SkView>("sketch_cmd", { cmd, px: px() });
  if (v) { setSketch(v); setPicks(p => p.filter(id => known(v, id))); redraw(); }
  return v;
};
const known = (v: SkView, id: string) => v.points.some(p => p.id === id) || v.curves.some(c => c.id === id) || v.constraints.some(c => c.id === id);
const refresh = async () => { const v = await call<SkView>("sketch_view", { px: px() }); if (v) { setSketch(v); redraw(); } };

/** Open the sketcher on the model's shapes (or its stored sketch). */
export const openSketch = async () => {
  const v = await call<SkView>("sketch_open", { px: px() });
  if (!v) return;
  watchZoom();
  setSketch(v); setPicks([]); setDraft([]); setSkTool(v.curves.length ? "select" : "rect");
  setRegionFill(false);
  setLayer({ id: "sketch", z: 50, draw });
  setClickHook(click);
  window.addEventListener("keydown", keys, true);
  redraw();
};
const close = () => {
  setSketch(null); setDraft([]); setPicks([]); setEditing(null);
  removeLayer("sketch"); setClickHook(null); setRegionFill(true);
  window.removeEventListener("keydown", keys, true);
  redraw();
};
/** Finish: the sketch's regions become the model's shapes. */
export const finishSketch = async () => {
  const o = await loadOut("sketch_finish");
  if (o) close();
};
export const cancelSketch = async () => { await call("sketch_cancel"); close(); };

// Dimensions are laid out for the zoom: lay them out again when it changes.
// (Started on the first open: the canvas and this file import each other.)
let zoomTimer = 0, watching = false;
const watchZoom = () => {
  if (watching) return;
  watching = true;
  createRoot(() => createEffect(on(() => xf().k, () => { if (!sketching()) return; clearTimeout(zoomTimer); zoomTimer = window.setTimeout(refresh, 120); }, { defer: true })));
};

// ---------- picking (screen distances)
const near = (a: Pt, b: Pt) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const segDist = (p: Pt, a: Pt, b: Pt) => {
  const dx = b[0] - a[0], dy = b[1] - a[1], L = dx * dx + dy * dy, t = L ? Math.max(0, Math.min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / L)) : 0;
  return Math.hypot(p[0] - a[0] - t * dx, p[1] - a[1] - t * dy);
};
/** What is under the cursor (screen point): a point, a dimension's value, a constraint mark or a curve. */
const hit = (s: Pt): string | null => {
  const v = sketch();
  if (!v) return null;
  let best: [number, string] | null = null;
  const take = (d: number, id: string, lim: number) => { if (d < lim && (!best || d < best[0])) best = [d, id]; };
  for (const p of v.points) take(near(s, scr(p.at)) - 2, p.id, 8);
  for (const c of v.constraints) {
    if (c.text) take(near(s, scr(c.text)) - 3, c.id, 14);
    else if (c.on && MARK[c.kind]) take(near(s, markAt(c)), c.id, 8);
  }
  if (best) return (best as [number, string])[1];
  for (const c of v.curves) for (let i = 1; i < c.pts.length; i++) take(segDist(s, scr(c.pts[i - 1]), scr(c.pts[i])), c.id, 6);
  return best ? (best as [number, string])[1] : null;
};
/** A constraint mark sits a little off what it holds, so it does not cover it. */
const markAt = (c: SkCons): Pt => { const a = scr(c.on!); return [a[0] + 9, a[1] - 9]; };
const kindOf = (id: string): "point" | "line" | "round" | "cons" | null => {
  const v = sketch()!;
  if (v.points.some(p => p.id === id)) return "point";
  const c = v.curves.find(x => x.id === id);
  if (c) return c.kind === "line" ? "line" : "round";
  return v.constraints.some(x => x.id === id) ? "cons" : null;
};

/** Where a click places a point (mm): on a point near it, else on the grid, kept level or
 *  upright with the last point when it is nearly so. */
const place = (w: Pt, e: MouseEvent): Pt => {
  const v = sketch()!, s = toScreen(w);
  for (const p of v.points) if (near(s, scr(p.at)) < 9) return p.at;
  let m: Pt = [w[0] * 1000, w[1] * 1000];
  const g = (out()?.m.grid ?? 0) * 1000;
  if (snapOn() && g > 0 && !e.altKey) m = [Math.round(m[0] / g) * g, Math.round(m[1] / g) * g];
  const last = draft()[draft().length - 1];
  if (last && !e.altKey) {
    const a = scr(last), b = scr(m);
    if (Math.abs(b[1] - a[1]) < 6) m = [m[0], last[1]];
    else if (Math.abs(b[0] - a[0]) < 6) m = [last[0], m[1]];
  }
  return m;
};

let dragging: string | null = null, pending: Pt | null = null;
const dragTo = async (id: string, to: Pt) => {
  pending = to;
  if (busy) return;
  busy = true;
  while (pending) { const t = pending; pending = null; await call<SkView>("sketch_cmd", { cmd: { type: "drag", id, to: t }, px: px() }).then(v => { if (v) { setSketch(v); redraw(); } }); }
  busy = false;
};

const click = (w: Pt, e: MouseEvent, phase: "down" | "move" | "up"): boolean => {
  if (!sketching() || e.button === 1 || (e.buttons & 4)) return false;
  const s = toScreen(w), t = skTool();
  if (phase === "move") {
    setHot(hit(s));
    setCursorMm(t === "select" || t === "dim" ? null : place(w, e));
    if (dragging && e.buttons & 1) dragTo(dragging, [w[0] * 1000, w[1] * 1000]);
    redraw();
    return t !== "select" || dragging !== null;
  }
  if (phase === "up") { const was = dragging !== null; dragging = null; return was; }
  if (e.button !== 0) return false;
  if (t === "select") {
    const id = hit(s);
    if (id && kindOf(id) === "point") dragging = id;
    if (!id) { setPicks([]); redraw(); return false; }
    setPicks(p => (e.shiftKey || e.ctrlKey ? (p.includes(id) ? p.filter(x => x !== id) : [...p, id]) : [id]));
    redraw();
    return true;
  }
  if (t === "dim") { dimClick(hit(s)); return true; }
  const m = place(w, e), d = [...draft(), m];
  if (t === "line") {
    if (d.length >= 2) {
      const [a, b] = d.slice(-2);
      if (near(a, b) < 1e-9) { setDraft([]); return true; }
      skRun({ type: "line", pts: [a, b] });
      // Closing on the first point ends the chain.
      if (near(m, d[0]) < 1e-9) { setDraft([]); return true; }
      setDraft([m]);
    } else setDraft(d);
  } else if (t === "rect" && d.length === 2) { setDraft([]); skRun({ type: "rect", a: d[0], b: d[1] }); }
  else if (t === "circle" && d.length === 2) { setDraft([]); const r = near(d[0], d[1]); if (r > 0) skRun({ type: "circle", c: d[0], r }); }
  else if (t === "arc" && d.length === 3) { setDraft([]); skRun({ type: "arc", a: d[0], b: d[1], through: d[2] }); }
  else setDraft(d);
  redraw();
  return true;
};

/** The dimension tool: a line gives its length, a circle its diameter, an arc its radius; two
 *  points their distance; a point and a line the distance between them. The value is asked for
 *  at once. */
const dimClick = async (id: string | null) => {
  if (!id) { setPicks([]); redraw(); return; }
  const k = kindOf(id), p = picks();
  const make = async (kind: string, ids: string[]) => {
    setPicks([]);
    const v = await skRun({ type: "dimension", kind, ids });
    const c = v?.constraints[v.constraints.length - 1];
    if (c?.text) editValue(c);
  };
  if (k === "cons") { const c = sketch()!.constraints.find(x => x.id === id); if (c?.value !== null && c) editValue(c); return; }
  if (p.length === 1 && kindOf(p[0]) === "point") {
    if (k === "point") return make("length", [p[0], id]);
    if (k === "line") return make("point_line", [p[0], id]);
  }
  if (k === "point") { setPicks([id]); redraw(); return; }
  const c = sketch()!.curves.find(x => x.id === id)!;
  return make(c.kind === "line" ? "length" : c.kind === "circle" ? "diameter" : "radius", [id]);
};
const editValue = (c: SkCons) => {
  if (!c.text) return;
  const s = scr(c.text);
  setEditing({ id: c.id, x: s[0], y: s[1], text: String(num(shown(c), 6)) });
};
const commitValue = async () => {
  const ed = editing();
  setEditing(null);
  if (!ed) return;
  const c = sketch()?.constraints.find(x => x.id === ed.id), x = Number(ed.text.replace(",", "."));
  if (!c || !Number.isFinite(x)) { if (ed.text.trim()) toast("Type a number."); return; }
  const value = isAngle(c) ? (x * Math.PI) / 180 : fromU("len", x) * 1000;
  if (Math.abs(value - (c.value ?? 0)) > 1e-12 * Math.max(1, Math.abs(value))) await skRun({ type: "set_value", id: c.id, value });
};

/** The constraints the picked items allow, as [kind, label, title]. */
export const allowed = (): [string, string, string][] => {
  const p = picks();
  if (!sketching() || !p.length) return [];
  const ks = p.map(kindOf), n = (k: string) => ks.filter(x => x === k).length, all = p.length;
  const out: [string, string, string][] = [];
  if (all === 2 && n("point") === 2) out.push(["coincident", "Coincident", "The two points become one"], ["horizontal", "Level", "The two points at one height"], ["vertical", "Upright", "One point above the other"]);
  if (all === 1 && n("line") === 1) out.push(["horizontal", "Horizontal", "The line runs level"], ["vertical", "Vertical", "The line runs upright"]);
  if (all === 2 && n("line") === 2) out.push(["parallel", "Parallel", "The lines run the same way"], ["perpendicular", "Perpendicular", "The lines meet square"], ["collinear", "Collinear", "The lines on one line"]);
  if (all === 2 && n("line") + n("round") === 2) out.push(["equal", "Equal", "The same length or radius"]);
  if (all === 2 && n("round") >= 1 && n("line") + n("round") === 2) out.push(["tangent", "Tangent", "Touching without crossing"]);
  if (all === 2 && n("round") === 2) out.push(["concentric", "Concentric", "The same centre"]);
  if (all === 2 && n("point") === 1 && n("line") === 1) out.push(["midpoint", "Midpoint", "The point halfway along the line"]);
  if (all === 2 && n("point") === 1 && n("line") + n("round") === 1) out.push(["point_on", "On curve", "The point on the line or circle"]);
  if (all === 1 && n("point") === 1) out.push(["fix", "Fix", "The point stays where it is"]);
  return out;
};
/** Picked items in the order the engine wants them: points first. */
const ordered = () => [...picks()].sort((a, b) => (kindOf(a) === "point" ? 0 : 1) - (kindOf(b) === "point" ? 0 : 1));
export const constrain = (kind: string) => skRun({ type: "constrain", kind, ids: ordered() }).then(() => setPicks([]));
export const angleDim = async () => {
  const v = await skRun({ type: "dimension", kind: "angle", ids: picks() });
  setPicks([]);
  const c = v?.constraints[v.constraints.length - 1];
  if (c) editValue(c);
};
export const deletePicked = () => { if (picks().length) skRun({ type: "delete", ids: picks() }); };
export const constructionPicked = () => {
  const v = sketch(), cs = picks().filter(id => v?.curves.some(c => c.id === id));
  if (cs.length) skRun({ type: "construction", ids: cs, on: !v!.curves.find(c => c.id === cs[0])!.construction });
};
export const toggleDriven = () => {
  const c = sketch()?.constraints.find(x => picks().includes(x.id) && x.value !== null);
  if (c) skRun({ type: "set_driven", id: c.id, driven: !c.driven });
};

const keys = (e: KeyboardEvent) => {
  if (!sketching() || (e.target as HTMLElement)?.tagName === "INPUT") return;
  const k = e.key.toLowerCase(), stop = () => { e.preventDefault(); e.stopPropagation(); };
  if (k === "escape") { stop(); if (draft().length) setDraft([]); else if (picks().length) setPicks([]); else setSkTool("select"); redraw(); }
  else if (k === "delete" || k === "backspace") { stop(); deletePicked(); }
  else if ((e.ctrlKey || e.metaKey) && k === "z") { stop(); skRun({ type: e.shiftKey ? "redo" : "undo" }); }
  else if ((e.ctrlKey || e.metaKey) && k === "y") { stop(); skRun({ type: "redo" }); }
  else if (e.key === "Enter" && !draft().length) { stop(); finishSketch(); }
  else if (!e.ctrlKey && !e.metaKey && !e.altKey) {
    const t = ({ l: "line", r: "rect", c: "circle", a: "arc", d: "dim", s: "select" } as Record<string, SkTool>)[k];
    if (t) { stop(); setSkTool(t); setDraft([]); redraw(); }
  }
};

// ---------- drawing
const draw = (ctx: CanvasRenderingContext2D, env: { css: (n: string) => string }) => {
  const v = sketch();
  if (!v) return;
  const css = env.css, p = picks(), h = hot(), bad = new Set(v.failing);
  const stroke = (pts: Pt[]) => { ctx.beginPath(); pts.forEach((q, i) => { const s = scr(q); if (i) ctx.lineTo(s[0], s[1]); else ctx.moveTo(s[0], s[1]); }); ctx.stroke(); };
  ctx.lineJoin = "round"; ctx.lineCap = "round";
  for (const c of v.curves) {
    const on = p.includes(c.id), over = h === c.id;
    if (on || over) { ctx.strokeStyle = css(on ? "--sel2" : "--sel"); ctx.lineWidth = 8; ctx.setLineDash([]); stroke(c.pts); }
    ctx.strokeStyle = c.construction ? css("--muted") : c.done ? css("--text") : css("--blue");
    ctx.lineWidth = c.construction ? 1 : 1.8;
    ctx.setLineDash(c.construction ? [6, 4] : []);
    stroke(c.pts);
  }
  ctx.setLineDash([]);
  // Dimensions: lines, arrows and the value.
  ctx.font = `500 11px ${css("--mono")}`; ctx.textAlign = "center"; ctx.textBaseline = "middle";
  for (const c of v.constraints) {
    if (!c.lines || !c.text) continue;
    const col = bad.has(c.id) ? css("--crit") : c.driven ? css("--muted") : css("--blue2");
    ctx.strokeStyle = col; ctx.fillStyle = col; ctx.lineWidth = 1;
    for (const l of c.lines) stroke(l);
    for (const [tip, d] of c.arrows ?? []) {
      const s = scr(tip), ang = Math.atan2(-d[1], d[0]), a1 = ang + Math.PI - 0.35, a2 = ang + Math.PI + 0.35;
      ctx.beginPath(); ctx.moveTo(s[0], s[1]); ctx.lineTo(s[0] + 8 * Math.cos(a1), s[1] + 8 * Math.sin(a1)); ctx.lineTo(s[0] + 8 * Math.cos(a2), s[1] + 8 * Math.sin(a2)); ctx.closePath(); ctx.fill();
    }
    const s = scr(c.text), txt = valueText(c), wdt = ctx.measureText(txt).width + 8;
    ctx.fillStyle = p.includes(c.id) || h === c.id ? css("--sel") : css("--bg2");
    ctx.fillRect(s[0] - wdt / 2, s[1] - 8, wdt, 16);
    ctx.fillStyle = col; ctx.fillText(txt, s[0], s[1]);
  }
  // Constraint marks.
  ctx.font = `600 10px ${css("--sans")}`;
  for (const c of v.constraints) {
    const m = MARK[c.kind];
    if (!m || !c.on) continue;
    const s = markAt(c), on = p.includes(c.id) || h === c.id;
    ctx.fillStyle = bad.has(c.id) ? css("--crit") : on ? css("--sel2") : css("--bg");
    ctx.strokeStyle = css("--line3"); ctx.lineWidth = 1;
    ctx.beginPath(); ctx.roundRect(s[0] - 7, s[1] - 7, 14, 14, 3); ctx.fill(); ctx.stroke();
    ctx.fillStyle = css("--text2"); ctx.fillText(m, s[0], s[1] + 0.5);
  }
  // Points: solid when held, open while still free.
  for (const q of v.points) {
    const s = scr(q.at), on = p.includes(q.id) || h === q.id;
    ctx.fillStyle = on ? css("--sel2") : q.done ? css("--text") : css("--bg");
    ctx.strokeStyle = q.done ? css("--text") : css("--blue"); ctx.lineWidth = 1.2;
    ctx.beginPath(); ctx.rect(s[0] - 3, s[1] - 3, 6, 6); ctx.fill(); ctx.stroke();
  }
  // The shape being drawn.
  const d = draft(), c = cursorMm(), t = skTool();
  if (d.length && c) {
    ctx.strokeStyle = css("--blue"); ctx.lineWidth = 1.2; ctx.setLineDash([4, 3]);
    if (t === "line") stroke([d[d.length - 1], c]);
    else if (t === "rect") stroke([d[0], [c[0], d[0][1]], c, [d[0][0], c[1]], d[0]]);
    else if (t === "circle") { const r = near(d[0], c), n = 64; stroke(Array.from({ length: n + 1 }, (_, i) => [d[0][0] + r * Math.cos((i / n) * 2 * Math.PI), d[0][1] + r * Math.sin((i / n) * 2 * Math.PI)] as Pt)); }
    else if (t === "arc") stroke(d.length === 1 ? [d[0], c] : arcThrough(d[0], d[1], c));
    ctx.setLineDash([]);
    // The size being drawn, beside the cursor.
    const L = t === "circle" ? 2 * near(d[0], c) : t === "rect" ? null : near(d[d.length - 1], c);
    const txt = t === "rect" ? `${num(toU("len", Math.abs(c[0] - d[0][0]) / 1000), 4)} × ${num(toU("len", Math.abs(c[1] - d[0][1]) / 1000), 4)} ${ulabel("len")}` : L !== null ? `${t === "circle" ? "⌀" : ""}${num(toU("len", L / 1000), 4)} ${ulabel("len")}` : "";
    if (txt) { const s = scr(c); ctx.fillStyle = css("--text2"); ctx.textAlign = "left"; ctx.fillText(txt, s[0] + 14, s[1] + 16); }
  }
};
/** Points along the arc from a to b through m (mm), for the preview. */
const arcThrough = (a: Pt, b: Pt, m: Pt): Pt[] => {
  const ax = a[0], ay = a[1], bx = b[0], by = b[1], cx = m[0], cy = m[1];
  const d = 2 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
  if (Math.abs(d) < 1e-12) return [a, b];
  const ux = ((ax * ax + ay * ay) * (by - cy) + (bx * bx + by * by) * (cy - ay) + (cx * cx + cy * cy) * (ay - by)) / d;
  const uy = ((ax * ax + ay * ay) * (cx - bx) + (bx * bx + by * by) * (ax - cx) + (cx * cx + cy * cy) * (bx - ax)) / d;
  const r = Math.hypot(ax - ux, ay - uy), t0 = Math.atan2(ay - uy, ax - ux), t1 = Math.atan2(by - uy, bx - ux), tm = Math.atan2(cy - uy, cx - ux);
  const norm = (x: number) => ((x % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI);
  let sw = norm(t1 - t0);
  if (norm(tm - t0) > sw) sw -= 2 * Math.PI;
  return Array.from({ length: 41 }, (_, i) => [ux + r * Math.cos(t0 + (sw * i) / 40), uy + r * Math.sin(t0 + (sw * i) / 40)] as Pt);
};

const TOOLS: [SkTool, string, string][] = [
  ["select", "Select", "Pick and drag (S)"], ["line", "Line", "Lines end to end; click the first point to close (L)"], ["rect", "Rectangle", "Two corners (R)"],
  ["circle", "Circle", "Centre, then a point on it (C)"], ["arc", "Arc", "Start, end, then a point it passes through (A)"], ["dim", "Dimension", "Click a line, circle or arc, or two points; type the size (D)"],
];
const STATUS: Record<string, string> = { "fully defined": "Fully defined", solved: "Solved", conflict: "Conflict", "not solved": "Not solved" };

/** The sketcher's bar over the view and the value box for dimensions. */
export const SketchOverlay = () => (
  <Show when={sketch()}>
    {v => (
      <>
        <div class="skbar" data-sketchbar>
          <div class="skrow">
            <For each={TOOLS}>{([k, label, title]) => <button classList={{ on: skTool() === k }} data-sktool={k} title={title} onClick={() => { setSkTool(k); setDraft([]); redraw(); }}>{label}</button>}</For>
          </div>
          <div class="skrow">
            <For each={allowed()}>{([k, label, title]) => <button data-skcons={k} title={title} onClick={() => constrain(k)}>{label}</button>}</For>
            <Show when={picks().length === 2 && picks().every(id => kindOf(id) === "line")}><button data-skangle title="The angle between the two lines" onClick={angleDim}>Angle</button></Show>
            <Show when={picks().some(id => sketch()?.constraints.some(c => c.id === id && c.value !== null))}><button data-skdriven title="A dimension that only measures, or drives again" onClick={toggleDriven}>Measure only</button></Show>
            <Show when={picks().some(id => kindOf(id) === "line" || kindOf(id) === "round")}><button data-skcon title="Construction lines guide the drawing and are left out of the region" onClick={constructionPicked}>Construction</button></Show>
            <Show when={picks().length}><button data-skdel title="Delete (Del)" onClick={deletePicked}>Delete</button></Show>
            <Show when={picks().length === 1 && sketch()?.constraints.find(c => c.id === picks()[0])}>{c => <span class="skhint">{NAME[c().kind] ?? (c().value !== null ? "Dimension: double-click the value to change it" : c().kind)}</span>}</Show>
            <Show when={!picks().length}><span class="skhint">{skTool() === "select" ? "Pick items to constrain them; drag a point." : skTool() === "dim" ? "Pick what to size." : "Click to place points; Esc stops."}</span></Show>
          </div>
          <div class="skrow">
            <span class={`skstate ${v().status === "conflict" ? "bad" : v().status === "fully defined" ? "good" : ""}`} data-skstatus title={v().failing.length ? `Conflicting: ${v().failing.join(", ")}` : "Free sizes left: drag to see what can still move"}>
              {STATUS[v().status] ?? v().status}{v().status === "solved" ? `, ${v().dof} free` : ""} · {v().regions === 1 ? "1 region" : `${v().regions} regions`}
            </span>
            <button disabled={!v().undo} title="Undo in the sketch (Ctrl+Z)" onClick={() => skRun({ type: "undo" })}>Undo</button>
            <button disabled={!v().redo} title="Redo in the sketch (Ctrl+Y)" onClick={() => skRun({ type: "redo" })}>Redo</button>
            <button class="primary" data-skfinish disabled={!v().regions} title="The regions become the flow region; boundaries stay on their edges (Enter)" onClick={finishSketch}>Finish</button>
            <button data-skcancel title="Leave the sketch; the model is as it was" onClick={cancelSketch}>Cancel</button>
          </div>
        </div>
        <Show when={editing()}>
          {ed => (
            <input class="skvalue" data-skvalue style={{ left: `${ed().x - 40}px`, top: `${ed().y - 11}px` }} value={ed().text}
              ref={el => setTimeout(() => { el.focus(); el.select(); })}
              onInput={e => setEditing({ ...ed(), text: e.currentTarget.value })}
              onKeyDown={e => { if (e.key === "Enter") { e.preventDefault(); commitValue(); } else if (e.key === "Escape") { e.preventDefault(); setEditing(null); } e.stopPropagation(); }}
              onBlur={commitValue} />
          )}
        </Show>
      </>
    )}
  </Show>
);

/** A double-click on a dimension's value changes it. */
export const sketchDblClick = (s: Pt): boolean => {
  if (!sketching()) return false;
  const id = hit(s), c = id ? sketch()!.constraints.find(x => x.id === id) : null;
  if (c && c.value !== null) { editValue(c); return true; }
  if (skTool() === "line" && draft().length) { setDraft([]); redraw(); return true; }
  return false;
};
