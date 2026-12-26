// The bottom panel's Tables (from Datum Mesh 0.10.2): boundaries, probes, plot lines and monitors,
// typed into as a sheet is. Every change goes to the engine as an ordinary edit (undoable; an
// impossible value is refused with the engine's reason); nothing here calculates. Paste from a
// sheet adds probes or lines copied from a spreadsheet.
import { For, Show, JSX } from "solid-js";
import { tableSub, setTableSub, out, M, act, toast, say, toU, fromU, ulabel, setSel, sel, KIND_NAME } from "./store";
import { ParamsTable, drivenBy } from "./params";
import { num, Boundary, BcKind, HeatBc, Monitor, MonitorKind, Probe, Line } from "./api";

/** A typed number in the shown units, or null when it is not one. */
const typed = (s: string) => { const v = Number(s.trim().replace(/[−–]/g, "-").replace(",", ".")); return s.trim() !== "" && isFinite(v) ? v : null; };
/** A cell typed into: the change goes when Enter is pressed or the cell is left; Esc puts it back. */
const Cell = (p: { v: string; set: (s: string) => unknown; title?: string; num?: boolean; disabled?: boolean }) =>
  <input class="tbcell" classList={{ n: p.num }} value={p.v} title={p.title} disabled={p.disabled}
    onKeyDown={e => { if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur(); if (e.key === "Escape") { e.currentTarget.value = p.v; e.currentTarget.blur(); } }}
    onChange={e => { const el = e.currentTarget, s = el.value; if (s !== p.v) Promise.resolve(p.set(s)).then(() => { el.value = p.v; }); }} />;
// (After the engine answers, the cell shows the model's value again: the new one, or the old one
//  when the change was refused.)
const NumCell = (p: { kind: string; v: number; set: (si: number) => unknown; disabled?: boolean; by?: string }) =>
  <Cell num v={num(toU(p.kind, p.v), 6)} disabled={p.disabled || !!drivenBy(p.by ?? "")} title={drivenBy(p.by ?? "") ? `Set by parameters: = ${drivenBy(p.by ?? "")}` : undefined} set={s => { const x = typed(s); if (x === null) return toast("Type a number."); return p.set(fromU(p.kind, x)); }} />;

// ---------------------------------------------------------------- boundaries
const KINDS: BcKind["type"][] = ["inlet", "pressure_inlet", "outlet", "wall", "symmetry", "periodic"];
const fresh = (k: BcKind["type"], old: BcKind, b: Boundary): BcKind | null => {
  if (k === old.type) return old;
  if (k === "periodic") {
    const other = M().boundaries.find(x => x.id !== b.id);
    if (!other) { toast("A periodic boundary repeats another one: add the boundary on the opposite edge first."); return null; }
    return { type: "periodic", partner: other.id, pressure_drop: 0 };
  }
  return k === "inlet" ? { type: "inlet", speed: 1, profile: "uniform" } : k === "outlet" ? { type: "outlet", pressure: 0 } : k === "pressure_inlet" ? { type: "pressure_inlet", pressure: 0 } : k === "wall" ? { type: "wall", u: [0, 0] } : { type: "symmetry" };
};
const heatOf = (k: HeatBc["type"], old: HeatBc): HeatBc => (k === old.type ? old : k === "temperature" ? { type: "temperature", t: M().physics.t_ref } : k === "flux" ? { type: "flux", q: 0 } : k === "convective" ? { type: "convective", h: 10, t_inf: M().physics.t_ref } : { type: "insulated" });
const setB = (b: Boundary, x: Partial<Boundary>) => act({ op: "set_boundary", boundary: { ...b, ...x } });

const Boundaries = () => <table class="tbl tbtab" data-table="boundaries"><thead><tr><th>Name</th><th>Kind</th><th class="n">Speed, pressure or wall velocity</th><th>Heat</th><th class="n">Temperature or flux</th><th class="n">Edges</th></tr></thead>
  <tbody><For each={M().boundaries}>{b => <tr classList={{ on: sel().kind === "boundary" && (sel() as { id: number }).id === b.id }} onClick={() => setSel({ kind: "boundary", id: b.id })}>
    <td><Cell v={b.name} set={s => setB(b, { name: s })} /></td>
    <td><select value={b.kind.type} onChange={e => { const k = fresh(e.currentTarget.value as BcKind["type"], b.kind, b); if (k) setB(b, { kind: k }); else e.currentTarget.value = b.kind.type; }}><For each={KINDS}>{k => <option value={k} selected={k === b.kind.type}>{KIND_NAME[k]}</option>}</For></select></td>
    <td class="n">{b.kind.type === "inlet" ? (b.kind.profile === "formula" || b.kind.profile === "table" ? <span class="muted" title="Set on the right, in the boundary's properties">{b.kind.profile === "formula" ? "by formula" : "by table"}</span>
        : b.kind.rate != null ? <span class="tbpair"><NumCell kind="flow" by={`bc:${b.id}.rate`} v={b.kind.rate} set={v => setB(b, { kind: { ...(b.kind as Extract<BcKind, { type: "inlet" }>), rate: v } })} /><i>{ulabel("flow")}</i></span>
        : <span class="tbpair"><NumCell kind="speed" by={`bc:${b.id}.speed`} v={b.kind.speed} set={v => setB(b, { kind: { ...(b.kind as Extract<BcKind, { type: "inlet" }>), speed: v } })} /><i>{ulabel("speed")} mean</i></span>)
      : b.kind.type === "outlet" || b.kind.type === "pressure_inlet" ? <span class="tbpair"><NumCell kind="pressure" by={`bc:${b.id}.pressure`} v={b.kind.pressure} set={v => setB(b, { kind: { type: (b.kind as { type: "outlet" | "pressure_inlet" }).type, pressure: v } })} /><i>{ulabel("pressure")}</i></span>
      : b.kind.type === "periodic" ? <span class="tbpair"><NumCell kind="pressure" by={`bc:${b.id}.drop`} v={b.kind.pressure_drop} set={v => setB(b, { kind: { ...(b.kind as Extract<BcKind, { type: "periodic" }>), pressure_drop: v } })} /><i>{ulabel("pressure")} drop</i></span>
      : b.kind.type === "wall" ? <span class="tbpair"><NumCell kind="speed" by={`bc:${b.id}.ux`} v={b.kind.u[0]} set={v => setB(b, { kind: { type: "wall", u: [v, (b.kind as Extract<BcKind, { type: "wall" }>).u[1]] } })} /><NumCell kind="speed" by={`bc:${b.id}.uy`} v={b.kind.u[1]} set={v => setB(b, { kind: { type: "wall", u: [(b.kind as Extract<BcKind, { type: "wall" }>).u[0], v] } })} /><i>{ulabel("speed")}</i></span>
      : <span class="muted">no flow across</span>}</td>
    <td><select disabled={!M().physics.heat} title={M().physics.heat ? "" : "Turn heat on (Physics) to set temperatures and heat fluxes"} onChange={e => setB(b, { heat: heatOf(e.currentTarget.value as HeatBc["type"], b.heat) })}>
      <For each={[["insulated", "Insulated"], ["temperature", "Temperature"], ["flux", "Heat flux"], ["convective", "To the outside"]] as const}>{([k, l]) => <option value={k} selected={k === b.heat.type}>{l}</option>}</For></select></td>
    <td class="n">{b.heat.type === "temperature" ? <span class="tbpair"><NumCell kind="temp" by={`bc:${b.id}.t`} disabled={!M().physics.heat} v={b.heat.t} set={v => setB(b, { heat: { type: "temperature", t: v } })} /><i>{ulabel("temp")}</i></span>
      : b.heat.type === "flux" ? <span class="tbpair"><NumCell kind="flux" by={`bc:${b.id}.q`} disabled={!M().physics.heat} v={b.heat.q} set={v => setB(b, { heat: { type: "flux", q: v } })} /><i>{ulabel("flux")}</i></span>
      : b.heat.type === "convective" ? <span class="tbpair"><NumCell kind="htc" by={`bc:${b.id}.h`} disabled={!M().physics.heat} v={b.heat.h} set={v => setB(b, { heat: { ...(b.heat as Extract<HeatBc, { type: "convective" }>), h: v } })} /><i>{ulabel("htc")}</i><NumCell kind="temp" by={`bc:${b.id}.tinf`} disabled={!M().physics.heat} v={b.heat.t_inf} set={v => setB(b, { heat: { ...(b.heat as Extract<HeatBc, { type: "convective" }>), t_inf: v } })} /><i>{ulabel("temp")}</i></span> : <span class="muted">—</span>}</td>
    <td class="n" classList={{ bad: !b.edges.length }}>{b.edges.length}</td></tr>}</For></tbody></table>;

// ---------------------------------------------------------------- probes, lines, monitors
const setProbes = (p: Probe[]) => act({ op: "set_probes", probes: p });
const setLines = (l: Line[]) => act({ op: "set_lines", lines: l });
const setMonitors = (m: Monitor[]) => act({ op: "set_monitors", monitors: m });
const at = <T,>(list: T[], i: number, x: Partial<T>) => list.map((v, k) => (k === i ? { ...v, ...x } : v));
const Del = (p: { run: () => void }) => <button class="tbdel" title="Delete this row" onClick={e => { e.stopPropagation(); p.run(); }}>×</button>;

const Probes = () => <table class="tbl tbtab" data-table="probes"><thead><tr><th>Name</th><th class="n">x ({ulabel("len")})</th><th class="n">y ({ulabel("len")})</th><th /></tr></thead>
  <tbody><For each={M().probes}>{(p, i) => <tr>
    <td><Cell v={p.name} set={s => setProbes(at(M().probes, i(), { name: s }))} /></td>
    <td class="n"><NumCell kind="len" v={p.x} set={v => setProbes(at(M().probes, i(), { x: v }))} /></td>
    <td class="n"><NumCell kind="len" v={p.y} set={v => setProbes(at(M().probes, i(), { y: v }))} /></td>
    <td><Del run={() => setProbes(M().probes.filter((_, k) => k !== i()))} /></td></tr>}</For></tbody></table>;

const Lines = () => <table class="tbl tbtab" data-table="lines"><thead><tr><th>Name</th><th class="n">x₁</th><th class="n">y₁</th><th class="n">x₂</th><th class="n">y₂</th><th class="n">Points</th><th /></tr></thead>
  <tbody><For each={M().lines}>{(l, i) => <tr>
    <td><Cell v={l.name} set={s => setLines(at(M().lines, i(), { name: s }))} /></td>
    <For each={[0, 1, 2, 3]}>{k => <td class="n"><NumCell kind="len" v={k < 2 ? l.a[k] : l.b[k - 2]} set={v => { const a = [...l.a] as [number, number], b = [...l.b] as [number, number]; if (k < 2) a[k] = v; else b[k - 2] = v; setLines(at(M().lines, i(), { a, b })); }} /></td>}</For>
    <td class="n"><Cell num v={String(l.n)} set={s => { const x = typed(s); if (x === null || x < 2) return toast("Type a whole number of points, 2 or more."); return setLines(at(M().lines, i(), { n: Math.round(x) })); }} /></td>
    <td><Del run={() => setLines(M().lines.filter((_, k) => k !== i()))} /></td></tr>}</For></tbody></table>;

const MONS: [MonitorKind["type"], string][] = [["drag", "Drag"], ["lift", "Lift"], ["flow_rate", "Flow rate"], ["pressure_drop", "Pressure drop"], ["mean_temperature", "Mean temperature"], ["heat_flow", "Heat flow"], ["nusselt", "Nusselt number"], ["speed", "Speed at a point"], ["temperature", "Temperature at a point"], ["heat_stored", "Heat stored in the fluid"]];
const monKind = (t: MonitorKind["type"], old: MonitorKind): MonitorKind => {
  const b = M().boundaries[0]?.id ?? 0, from = "boundary" in old ? old.boundary : "from" in old ? old.from : b;
  return t === "pressure_drop" ? { type: t, from, to: M().boundaries.find(x => x.id !== from)?.id ?? from } : t === "speed" || t === "temperature" ? { type: t, x: 0, y: 0 } : t === "heat_stored" ? { type: t } : { type: t, boundary: from } as MonitorKind;
};
const BSel = (p: { v: number; set: (id: number) => void }) => <select onChange={e => p.set(+e.currentTarget.value)}><For each={M().boundaries}>{b => <option value={b.id} selected={b.id === p.v}>{b.name}</option>}</For></select>;
const Monitors = () => <table class="tbl tbtab" data-table="monitors"><thead><tr><th>Name</th><th>Watches</th><th>Where</th><th /></tr></thead>
  <tbody><For each={M().monitors}>{(m, i) => <tr>
    <td><Cell v={m.name} set={s => setMonitors(at(M().monitors, i(), { name: s }))} /></td>
    <td><select onChange={e => setMonitors(at(M().monitors, i(), { kind: monKind(e.currentTarget.value as MonitorKind["type"], m.kind) }))}><For each={MONS}>{([k, l]) => <option value={k} selected={k === m.kind.type}>{l}</option>}</For></select></td>
    <td>{m.kind.type === "pressure_drop" ? <span class="tbpair"><BSel v={m.kind.from} set={v => setMonitors(at(M().monitors, i(), { kind: { ...(m.kind as Extract<MonitorKind, { type: "pressure_drop" }>), from: v } }))} /><i>to</i><BSel v={m.kind.to} set={v => setMonitors(at(M().monitors, i(), { kind: { ...(m.kind as Extract<MonitorKind, { type: "pressure_drop" }>), to: v } }))} /></span>
      : m.kind.type === "speed" || m.kind.type === "temperature" ? <span class="tbpair"><NumCell kind="len" v={m.kind.x} set={v => setMonitors(at(M().monitors, i(), { kind: { ...(m.kind as { type: "speed" | "temperature"; x: number; y: number }), x: v } }))} /><NumCell kind="len" v={m.kind.y} set={v => setMonitors(at(M().monitors, i(), { kind: { ...(m.kind as { type: "speed" | "temperature"; x: number; y: number }), y: v } }))} /><i>{ulabel("len")}</i></span>
      : m.kind.type === "heat_stored" ? <span class="muted">the whole fluid</span>
      : <BSel v={(m.kind as { boundary: number }).boundary} set={v => setMonitors(at(M().monitors, i(), { kind: { ...(m.kind as { type: "drag"; boundary: number }), boundary: v } }))} />}</td>
    <td><Del run={() => setMonitors(M().monitors.filter((_, k) => k !== i()))} /></td></tr>}</For></tbody></table>;

// ---------------------------------------------------------------- paste from a sheet
/** Rows of numbers from a spreadsheet: a text first cell is the row's name; a heading row and
 *  rows not understood are left out and counted. */
export const parseRows = (text: string, want: number) => {
  const rows: { name: string; v: number[] }[] = [];
  let skipped = 0;
  for (const line of text.split(/\r?\n/)) {
    let cells = line.split(/\t|;|,(?=\s*[-−+]?\d)/).map(c => c.trim()).filter(c => c !== "");
    if (!cells.length) continue;
    let name = "";
    if (typed(cells[0]) === null) { name = cells[0]; cells = cells.slice(1); }
    const v = cells.map(typed);
    if (v.length !== want || v.some(x => x === null)) { skipped++; continue; }
    rows.push({ name, v: v as number[] });
  }
  return { rows, skipped };
};
const paste = async (what: "probes" | "lines") => {
  let text = "";
  try { text = await navigator.clipboard.readText(); } catch { return toast("The clipboard could not be read: copy the cells again and try once more."); }
  const { rows, skipped } = parseRows(text, what === "probes" ? 2 : 4);
  if (!rows.length) return toast(what === "probes" ? `Nothing to paste: copy rows of x and y (a probe each, in ${ulabel("len")}), with a name first if you like.` : `Nothing to paste: copy rows of x₁, y₁, x₂, y₂ (a line each, in ${ulabel("len")}), with a name first if you like.`);
  const L = (x: number) => fromU("len", x);
  const ok = what === "probes"
    ? await setProbes([...M().probes, ...rows.map((r, k) => ({ name: r.name || `Probe ${M().probes.length + k + 1}`, x: L(r.v[0]), y: L(r.v[1]) }))])
    : await setLines([...M().lines, ...rows.map((r, k) => ({ name: r.name || `Line ${M().lines.length + k + 1}`, a: [L(r.v[0]), L(r.v[1])] as [number, number], b: [L(r.v[2]), L(r.v[3])] as [number, number], n: 101 }))]);
  if (ok) say(`Pasted from a sheet: ${rows.length} ${what === "probes" ? "probe" : "line"}${rows.length === 1 ? "" : "s"}${skipped ? `; ${skipped} row${skipped === 1 ? "" : "s"} not understood, left out` : ""}.`, skipped ? "warn" : "info");
};

const SUB: [string, string, () => JSX.Element][] = [["params", "Parameters", () => ParamsTable()], ["boundaries", "Boundaries", Boundaries], ["probes", "Probes", Probes], ["lines", "Lines", Lines], ["monitors", "Monitors", Monitors]];
const [sub, setSub] = [tableSub, setTableSub];
export const Tables = () => (
  <Show when={out()} fallback={<p class="muted tbnone">Open or start a model first.</p>}>
    <div class="tbwrap">
      <div class="tbbar">
        <For each={SUB}>{([k, l]) => <button class="tbsub" classList={{ on: sub() === k }} onClick={() => setSub(k)}>{l} <small>{(M() as unknown as Record<string, unknown[]>)[k].length}</small></button>}</For>
        <span class="grow" />
        <Show when={sub() === "probes" || sub() === "lines"}><button class="btn sm" onClick={() => paste(sub() as "probes" | "lines")} title="Add rows copied from a spreadsheet">Paste from a sheet</button></Show>
        <span class="muted small">Type into a cell and press Enter. Values in the model's units ({M().units}).</span>
      </div>
      <div class="tbscroll"><For each={SUB}>{([k, , C]) => <Show when={sub() === k}>{C()}</Show>}</For>
        <Show when={sub() !== "params" && !(M() as unknown as Record<string, unknown[]>)[sub()].length}><p class="muted tbnone">{sub() === "boundaries" ? "No boundaries yet: Physics › Inlet, Outlet, Wall or Symmetry." : sub() === "probes" ? "No probes yet: Results › Probe, or paste rows of x and y." : sub() === "lines" ? "No plot lines yet: Results › Line Plot, or paste rows of x₁, y₁, x₂, y₂." : "No monitors yet: add them in Results (on the right)."}</p></Show>
      </div>
    </div>
  </Show>
);
