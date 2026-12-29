// What is true of the model and its results, in words (from Datum Mesh 0.10.3): the status badges
// above the 2D view (model, solve, balance, kept apart and never one green "safe"), and the
// results tree. Everything shown is what the engine worked out; nothing here calculates physics.
import { For, Show, createMemo, createResource, createRoot } from "solid-js";
import { num } from "./api";
import { out, M, call, fmt, setSel, setTab } from "./store";
import { Icon } from "./ui";
import { Help } from "./help";
import { issues, iterations, summary, running, rows, times, inTime, probeData, frame, setView as setViewModel } from "./sim";
import type { ValueRow } from "./sim";
import { openView } from "./side";

export interface FieldRange { id: string; name: string; kind: string; min: number; max: number }

// The values and the fields' ranges of the current results, fetched once per revision.
const live = createRoot(() => {
  const key = () => (out()?.has_results ? `${out()!.revision}|${summary()?.history.length ?? 0}|${frame()}` : null);
  const [values] = createResource(key, () => call<ValueRow[]>("values"));
  const [ranges] = createResource(key, () => call<FieldRange[]>("field_ranges"));
  return { values, ranges };
});
export const valuesNow = () => (out()?.has_results ? live.values() ?? null : null);
export const rangesNow = () => (out()?.has_results ? live.ranges() ?? null : null);

/** Mass and heat balance from the values: the net flow over the flow in, and the heat carried out
 *  against the heat conducted in. Null when there is nothing to judge. */
export const balance = createRoot(() => createMemo(() => {
  const v = valuesNow(); if (!v) return null;
  const get = (name: string) => v.find(r => r.name === name)?.value;
  const net = get("Net flow through all boundaries") ?? 0, inflow = get("Flow in") ?? 0;
  const mass = inflow > 0 ? Math.abs(net) / inflow : null;
  let heat: number | null = null;
  // In time the fluid stores heat too: conducted in = carried out + the rate it stores.
  const conducted = get("Heat conducted in through boundaries"), carried = get("Heat carried out by the flow"), stored = get("Rate the fluid stores heat") ?? 0;
  if (conducted !== undefined && carried !== undefined) {
    const scale = Math.max(Math.abs(carried), Math.abs(stored), v.filter(r => r.name.endsWith(": heat into the fluid")).reduce((s, r) => s + Math.abs(r.value), 0));
    heat = scale > 0 ? Math.abs(conducted - carried - stored) / scale : 0;
  }
  return { mass, heat };
}));

type Badge = [string, string, string, () => void];
export const StatusBadges = () => {
  const model = (): Badge => {
    const o = out()!, found = issues();
    const errors = found ? found.filter(i => i.level === "error").length : (o.geometry_problem && o.m.shapes.length ? 1 : 0) + (o.edges.some(e => !e.boundary && !e.interface) ? 1 : 0);
    const go = () => openView("checks");
    if (!o.m.shapes.length) return ["none", "Empty", "Draw the flow region first", go];
    return errors ? ["bad", `${errors} to fix`, "The setup check found what stops a solve: see Checks", go] : ["ok", "Ready", found ? "The setup check found nothing that stops a solve" : "Nothing missing that the model shows; Checks runs the full list", go];
  };
  const solve = (): Badge => {
    const go = () => openView("solve");
    if (running()) return ["warn", inTime() ? (times().length ? `t = ${fmt("time", times()[times().length - 1].t, 3)}` : "Starting") : `Solving · ${Math.max(0, rows().length - 1)}`, "A solve is running", go];
    const s = summary();
    if (!out()!.has_results || !s) return ["none", "Not solved", "Solve › Solve meshes and solves", go];
    // In time: the time reached (a march that stopped early is not "converged").
    if (s.t != null) return s.converged ? ["ok", `t = ${fmt("time", s.t, 3)}`, s.message, go] : ["warn", `Stopped at t = ${fmt("time", s.t, 3)}`, s.message, go];
    // Solved by SU2 (0.2.13) or OpenFOAM (0.2.14): said on the badge, so its answer is never taken for Datum Flow's own.
    const by = s.solver ? `${s.solver} · ` : "";
    if (s.converged) return ["ok", `${by}Converged in ${iterations(s)}`, s.message, go];
    return s.stopped ? ["warn", `${by}Stopped`, s.message, go] : ["bad", `${by}Did not converge`, s.message, go];
  };
  const bal = (): Badge => {
    const go = () => openView("values"), b = balance();
    if (!b) return ["none", "Not checked", "Mass and heat are checked after a solve", go];
    const parts = [b.mass !== null ? `mass ${num(b.mass * 100, 2)} %` : "closed region", ...(b.heat !== null ? [`heat ${num(b.heat * 100, 2)} %`] : [])];
    const bad = (b.mass ?? 0) > 1e-6 || (b.heat ?? 0) > 0.02;
    return [bad ? "warn" : "ok", parts.join(" · "), `What goes in against what comes out: ${b.mass !== null ? "net flow over the flow in" : "no flow comes in (a closed region)"}${b.heat !== null ? "; heat carried out (and, in time, the rate the fluid stores it) against heat conducted in" : ""}`, go];
  };
  return <Show when={out()}><div class="stbar">
    <For each={[["model", "Model", model] as const, ["solve", "Solve", solve] as const, ["balance", "Balance", bal] as const]}>{([id, label, f]) => {
      const b = createMemo(f);
      return <button class={`stb ${b()[0]}`} data-badge={id} title={b()[2]} onClick={() => b()[3]()}><b>{label}</b>{b()[1]}</button>;
    }}</For><Help k="badges" />
  </div></Show>;
};

/** The Results tab of the tree: what was solved, each field's range, monitors, probes and lines, checks. */
export const ResultsTree = () => {
  const s = () => summary();
  const show = (id: string) => { setViewModel({ field: id }); openView("results"); };
  const Row = (p: { icon: string; label: string; note?: string; head?: boolean; level?: number; run?: () => void; on?: boolean; title?: string; two?: boolean }) =>
    <button class="ti" classList={{ head: p.head, leaf: !p.run, on: p.on, two: p.two }} style={{ "padding-left": `${8 + (p.level ?? 0) * 14}px` }} onClick={() => p.run?.()} title={p.title ?? p.label}><Icon n={p.icon} /><span>{p.label}</span>{p.note && <small>{p.note}</small>}</button>;
  const SIGNED = ["pressure", "temperature", "vorticity", "u", "v", "stream"];
  const monLast = (i: number) => { const m = s()?.monitors; return m && m.length ? m[m.length - 1][i] : NaN; };
  return <div class="tlist rtree">
    <Show when={out()?.has_results && s()} fallback={<div class="rtempty"><Icon n="contour" size={22} /><b>No results yet</b><span>Solve the model: what it found is listed here, each field with its range.</span></div>}>
      <Show when={s()!.t == null} fallback={<Row icon="clock" label={s()!.converged ? `At t = ${fmt("time", s()!.t!, 4)}` : `Stopped at t = ${fmt("time", s()!.t!, 4)}`} note={`${(s()!.times ?? []).length} steps · ${num(s()!.stats.seconds, 2)} s`} head title={s()!.message} run={() => openView("solve")} />}>
        <Row icon="solve" label={`${s()!.converged ? "Converged" : s()!.stopped ? "Stopped" : "Did not converge"}${s()!.solver ? ` (${s()!.solver})` : ""}`} note={`${iterations(s()!)} it. · ${num(s()!.stats.seconds, 2)} s`} head title={s()!.message} run={() => openView("solve")} />
      </Show>
      <div class="rtmsg">{s()!.message}</div>
      <Row icon="contour" label="Fields" head />
      <For each={rangesNow() ?? []}>{r => <Row icon={r.id.startsWith("f:") ? "formula" : r.id === "stream" ? "stream" : r.id === "temperature" ? "temp" : r.id === "pressure" ? "pressure" : r.id === "vorticity" ? "vort" : "speed"} label={r.name} level={1}
        two on={M().view.field === r.id} note={SIGNED.includes(r.id) || r.id.startsWith("f:") ? `${fmt(r.kind, r.min, 3)} to ${fmt(r.kind, r.max, 3)}` : `up to ${fmt(r.kind, r.max, 3)}`} run={() => show(r.id)} />}</For>
      <Show when={s()!.monitor_names.length}>
        <Row icon="monitor" label="Monitors" head run={() => { setTab("solve"); openView("solve"); }} />
        <For each={s()!.monitor_names}>{(n, i) => <Row icon="monitor" label={n} level={1} note={fmt(s()!.monitor_kinds[i()] ?? "ratio", monLast(i()), 4)} />}</For>
      </Show>
      <Show when={M().probes.length || M().lines.length || M().seeds?.length}>
        <Row icon="plots" label="Probes and lines" head run={() => openView("plots")} />
        <For each={probeData()}>{([n, smp]) => <Row icon="probe" label={n} level={1} note={smp.inside ? fmt("speed", smp.speed, 3) : "outside"} run={() => openView("plots")} />}</For>
        <For each={M().lines}>{(l, i) => <Row icon="lineplot" label={l.name || `Line ${i() + 1}`} level={1} note={(() => { const q = valuesNow()?.find(r => r.name === `${l.name || `Line ${i() + 1}`}: flow across`); return q ? fmt("flow", q.value, 3) : `${l.n} points`; })()} run={() => openView("plots")} />}</For>
        <For each={M().seeds ?? []}>{(l, i) => <Row icon="paths" label={l.name || `Seed line ${i() + 1}`} level={1} note={`${l.n} particles`} run={() => openView("values")} />}</For>
      </Show>
      <Row icon="check" label="Checks" head run={() => openView("values")} />
      <Show when={balance()}>{b => <>
        <Row icon="check" label="Mass balance" level={1} note={b().mass !== null ? `${num(b().mass! * 100, 2)} %` : "closed region"} run={() => openView("values")} />
        <Show when={b().heat !== null}><Row icon="heat" label="Heat balance" level={1} note={`${num(b().heat! * 100, 2)} %`} run={() => openView("values")} /></Show>
      </>}</Show>
      <Row icon="values" label="Values" head run={() => openView("values")} />
    </Show>
  </div>;
};

/** Selects what a finding of the setup check is about. */
export const selectFor = (text: string, boundary: number) => {
  const o = out(); if (!o) return;
  if (boundary) { setSel({ kind: "boundary", id: boundary }); setTab("physics"); return; }
  const free = o.edges.find(e => !e.boundary && !e.interface);
  if (/no boundary/i.test(text) && free) { setSel({ kind: "edge", shape: free.shape, edge: free.edge }); setTab("physics"); return; }
  const named = o.m.shapes.find(sh => text.includes(`"${sh.name}"`));
  if (named) { setSel({ kind: "shape", id: named.id }); setTab("geometry"); return; }
  if (/draw|outline|shape|polygon|circle|crosses|area/i.test(text)) { setSel({ kind: "geometry" }); setTab("geometry"); return; }
  if (/mesh|triangle|y⁺/i.test(text)) { setSel({ kind: "mesh" }); setTab("mesh"); return; }
  if (/turbulence model/.test(text) && !/y⁺/.test(text)) { setSel({ kind: "physics" }); setTab("physics"); return; }
  if (/turbulent|Re ≈|Ra ≈/.test(text)) { setSel({ kind: "solver" }); setTab("solve"); return; }
  if (/heat|temperature|gravity|buoyancy/i.test(text)) { setSel({ kind: "physics" }); setTab("physics"); return; }
  setSel({ kind: "boundaries" }); setTab("physics");
};
