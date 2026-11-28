// Parameters and sweeps (0.1.8). Parameters are named values (SI in the model, shown in the
// model's units); a use ties one value of the model (an inlet speed, a temperature, a sketch
// dimension…) to an expression over them. The engine works every use out after each edit; this
// file only shows and sends. A sweep runs the model at each value of one parameter on the
// engine's worker thread and tabulates the monitors' final values.
import { For, Show, createMemo, createResource, createSignal } from "solid-js";
import { out, M, act, call, toast, say, unit, running, setRunning } from "./store";
import { listen, num, Param, Use, ParamTarget, SweepTable, SweepProgress } from "./api";
import { LineChart } from "./simui";

// ---------- units: the model's display units, with angles in degrees and plain numbers as they are
export const KINDS: [string, string][] = [["", "Number"], ["len", "Length"], ["speed", "Speed"], ["pressure", "Pressure"], ["temp", "Temperature"], ["dtemp", "Temperature difference"], ["flux", "Heat flux"], ["density", "Density"], ["viscosity", "Viscosity"], ["accel", "Acceleration"], ["angle", "Angle"]];
const u = (kind: string) => (kind === "angle" ? { factor: 180 / Math.PI, offset: 0, label: "°" } : kind === "" ? { factor: 1, offset: 0, label: "" } : unit(kind));
export const pTo = (kind: string, v: number) => v * u(kind).factor + u(kind).offset;
export const pFrom = (kind: string, v: number) => (v - u(kind).offset) / u(kind).factor;
export const pLab = (kind: string) => u(kind).label;
export const pFmt = (kind: string, v: number | null | undefined, sig = 5) => (v === null || v === undefined || !isFinite(v) ? "—" : `${num(pTo(kind, v), sig)}${pLab(kind) ? " " + pLab(kind) : ""}`);
const typed = (s: string) => { const v = Number(s.trim().replace(/[−–]/g, "-").replace(",", ".")); return s.trim() !== "" && isFinite(v) ? v : null; };

/** The values parameters can drive, fetched again when the model changes. */
const [targets] = createResource(() => out()?.revision, () => call<ParamTarget[]>("targets"));
export const targetList = () => targets() ?? [];
/** The expression that sets a target, if a parameter drives it. */
export const drivenBy = (id: string) => out()?.m.uses?.find(x => x.target === id)?.expr ?? null;

const setParams = (params: Param[], uses: Use[] = M().uses) => act({ op: "set_params", params, uses });
const freshName = () => { for (let i = 1; ; i++) { const n = `P${i}`; if (!M().params.some(p => p.name === n)) return n; } };

const In = (p: { v: string; set: (s: string) => unknown; num?: boolean; title?: string; list?: string; data?: string }) =>
  <input class="tbcell" classList={{ n: p.num }} value={p.v} title={p.title} list={p.list} data-cell={p.data}
    onKeyDown={e => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") { e.currentTarget.value = p.v; e.currentTarget.blur(); } }}
    onChange={e => { const el = e.currentTarget, s = el.value; if (s !== p.v) Promise.resolve(p.set(s)).then(() => { el.value = p.v; }); }} />;
const Del = (p: { run: () => void }) => <button class="tbdel" title="Delete this row" onClick={e => { e.stopPropagation(); p.run(); }}>×</button>;

/** The Parameters table (bottom panel › Tables › Parameters): the parameters, then their uses. */
export const ParamsTable = () => {
  const ps = () => M().params, us = () => M().uses;
  const at = (i: number, x: Partial<Param>) => ps().map((p, k) => (k === i ? { ...p, ...x } : p));
  const useAt = (i: number, x: Partial<Use>) => us().map((w, k) => (k === i ? { ...w, ...x } : w));
  const target = (id: string) => targetList().find(t => t.id === id);
  const free = () => targetList().filter(t => !us().some(w => w.target === t.id));
  const addUse = () => {
    const t = free()[0];
    if (!ps().length) return toast("Add a parameter first.");
    if (!t) return toast("Every value parameters can drive is already set by one.");
    // A new use starts at the first parameter of the same kind, else the value it has now.
    const same = ps().find(p => p.kind === t.kind);
    return setParams(ps(), [...us(), { target: t.id, expr: same ? same.name : String(t.value) }]);
  };
  return <div class="ptables">
    <table class="tbl tbtab" data-table="params"><thead><tr><th>Parameter</th><th class="n">Value</th><th>Kind</th><th>Note</th><th /></tr></thead>
      <tbody><For each={ps()}>{(p, i) => <tr>
        <td><In v={p.name} data="pname" set={s => setParams(at(i(), { name: s.trim() }), us().map(w => ({ ...w, expr: w.expr.replace(new RegExp(`\\b${p.name}\\b`, "g"), s.trim()) })))} title="Its name in expressions: letters, digits and _" /></td>
        <td class="n"><span class="tbpair"><In num data="pvalue" v={String(num(pTo(p.kind, p.value), 6))} set={s => { const x = typed(s); if (x === null) return toast("Type a number."); return setParams(at(i(), { value: pFrom(p.kind, x) })); }} /><i>{pLab(p.kind)}</i></span></td>
        <td><select onChange={e => setParams(at(i(), { kind: e.currentTarget.value }))}><For each={KINDS}>{([k, l]) => <option value={k} selected={k === p.kind}>{l}</option>}</For></select></td>
        <td><In v={p.note} set={s => setParams(at(i(), { note: s }))} /></td>
        <td><Del run={() => { const used = us().filter(w => new RegExp(`\\b${p.name}\\b`).test(w.expr)); if (used.length) return toast(`${p.name} is used by ${used.length} value${used.length === 1 ? "" : "s"}: change or delete those uses first.`); setParams(ps().filter((_, k) => k !== i())); }} /></td></tr>}</For></tbody></table>
    <p class="tbadd"><button class="btn sm" data-addparam onClick={() => setParams([...ps(), { name: freshName(), value: 1, kind: "", note: "" }])}>Add a parameter</button></p>
    <table class="tbl tbtab" data-table="uses"><thead><tr><th>Sets</th><th>= Expression (SI units)</th><th class="n">Now</th><th /></tr></thead>
      <tbody><For each={us()}>{(w, i) => <tr>
        <td><select onChange={e => setParams(ps(), useAt(i(), { target: e.currentTarget.value }))}>
          <Show when={!target(w.target)}><option value={w.target} selected>{w.target} (no longer in the model)</option></Show>
          <For each={targetList().filter(t => t.id === w.target || !us().some(x => x.target === t.id))}>{t => <option value={t.id} selected={t.id === w.target}>{t.label}</option>}</For></select></td>
        <td><In v={w.expr} data="expr" set={s => setParams(ps(), useAt(i(), { expr: s }))} title={`An expression over the parameters (${ps().map(p => p.name).join(", ") || "none yet"}), e.g. 2 * U or sqrt(A) + 0.01; numbers are in SI units`} /></td>
        <td class="n">{target(w.target) ? pFmt(target(w.target)!.kind, target(w.target)!.value) : <span class="bad">—</span>}</td>
        <td><Del run={() => setParams(ps(), us().filter((_, k) => k !== i()))} /></td></tr>}</For></tbody></table>
    <p class="tbadd"><button class="btn sm" data-adduse onClick={addUse}>Drive a value</button>
      <span class="muted small">A value driven by a parameter follows it after every change: change the parameter, not the value. Expressions are in SI units (m, m/s, Pa, K).</span></p>
  </div>;
};

// ---------- sweeps
const [table, setTable] = createSignal<SweepTable | null>(null);
const [progress, setProgress] = createSignal<SweepProgress | null>(null);
export const [sweeping, setSweeping] = createSignal(false);
let wired = false;
const wire = () => {
  if (wired) return;
  wired = true;
  listen("sweep-progress", (p: SweepProgress) => { setProgress(p); if (p.row) setTable(t => (t ? { ...t, rows: [...t.rows, p.row!] } : t)); });
  listen("sweep-done", (d: { table?: SweepTable; error?: string }) => {
    setSweeping(false); setRunning(false); setProgress(null);
    if (d.error) { toast(d.error); return; }
    setTable(d.table!);
    const bad = d.table!.rows.filter(r => !r.converged).length;
    say(`Sweep of ${d.table!.param}: ${d.table!.rows.length} value${d.table!.rows.length === 1 ? "" : "s"} run${d.table!.stopped ? " (stopped)" : ""}${bad ? `, ${bad} did not converge` : ""}.`, bad ? "warn" : "info");
  });
};
export const runSweep = async () => {
  wire();
  if (running()) return toast("A solve is running: wait for it or stop it.");
  const sw = M().sweep;
  if (!sw.param || !sw.values.length) return toast("Choose the parameter and its values first.");
  if (!M().monitors.length) return toast("A sweep collects the monitors' values: add a monitor first (Tables › Monitors, or Results).");
  const p = M().params.find(x => x.name === sw.param)!;
  setTable({ param: p.name, kind: p.kind, monitor_names: M().monitors.map(m => m.name), monitor_kinds: [], rows: [], stopped: false });
  setProgress({ done: 0, total: sw.values.length, value: sw.values[0], row: null, iteration: 0 });
  setSweeping(true); setRunning(true);
  try { await (await import("./api")).invoke("sweep_start"); } catch (e) { setSweeping(false); setRunning(false); setProgress(null); toast(String(e)); }
};
export const stopSweep = () => call("solve_stop");

/** Values from "a to b in n steps", or a list "a, b, c" (display units). */
export const parseValues = (s: string): number[] | string => {
  const t = s.trim().replace(/[−–]/g, "-");
  const range = /^(-?[\d.eE+-]+)\s*(?:to|\.\.|:)\s*(-?[\d.eE+-]+)\s*(?:in|,|step[s]?)?\s*(\d+)\s*(?:steps|values|points)?$/i.exec(t);
  if (range) {
    const [a, b, n] = [Number(range[1]), Number(range[2]), Math.round(Number(range[3]))];
    if (!isFinite(a) || !isFinite(b) || n < 2 || n > 200) return "Give a range as: 0.01 to 0.05 in 5 (2 to 200 values).";
    return Array.from({ length: n }, (_, i) => a + ((b - a) * i) / (n - 1));
  }
  const v = t.split(/[;\s]+|,(?=\s*-?\d)/).filter(x => x !== "").map(x => Number(x));
  if (!v.length || v.some(x => !isFinite(x))) return "Type the values separated by commas or spaces, or a range such as 0.01 to 0.05 in 5.";
  if (v.length > 200) return "A sweep runs at most 200 values.";
  return v;
};

/** The Sweep page: the parameter, its values, Run and Stop, the table and a chart per monitor. */
export const SweepPage = () => {
  wire();
  const [shown] = createResource(() => out()?.path ?? out()?.m.name, () => call<SweepTable | null>("sweep_table").then(t => { if (t && !table()) setTable(t); return t; }));
  void shown;
  const sw = () => M().sweep, p = () => M().params.find(x => x.name === sw().param);
  const valuesText = () => sw().values.map(v => num(pTo(p()?.kind ?? "", v), 6)).join(", ");
  const setVals = (s: string) => { const v = parseValues(s); if (typeof v === "string") return toast(v); return act({ op: "set_sweep", sweep: { param: sw().param, values: v.map(x => pFrom(p()?.kind ?? "", x)) } }); };
  const t = table;
  const kindOf = (i: number) => t()?.monitor_kinds[i] ?? "ratio";
  const series = (i: number) => () => [{ label: t()!.monitor_names[i], points: true, data: t()!.rows.filter(r => r.monitors[i] !== null && isFinite(r.monitors[i]!)).map(r => ({ x: pTo(t()!.kind, r.value), y: pTo(kindOf(i), r.monitors[i]!) })) }];
  const csv = async () => { const data = await call<string>("export_text", { what: "sweep" }); if (data === undefined) return; const path = await call<string | null>("save_file", { name: `${M().name} sweep of ${t()?.param}.csv`, data }); if (path) toast(`Saved ${path}`, true); };
  const pct = createMemo(() => { const g = progress(); return g ? Math.round((100 * g.done) / Math.max(1, g.total)) : 0; });
  return <div class="sweep">
    <section class="pgcard"><h3>What to run</h3>
      <Show when={M().params.length} fallback={<p class="muted">No parameters yet. Add one in the bottom panel (Tables › Parameters) and make it drive a value, such as the inlet speed.</p>}>
        <div class="swform">
          <label>Parameter</label><select data-swparam onChange={e => act({ op: "set_sweep", sweep: { param: e.currentTarget.value, values: [] } })}>
            <option value="" selected={!sw().param}>Choose…</option>
            <For each={M().params}>{x => <option value={x.name} selected={x.name === sw().param}>{x.name}{x.note ? ` — ${x.note}` : ""}</option>}</For></select>
          <label>Values {p() && pLab(p()!.kind) ? `(${pLab(p()!.kind)})` : ""}</label>
          <In v={valuesText()} data="swvalues" set={setVals} title="Commas between values, or a range: 0.01 to 0.05 in 5" />
        </div>
        <p class="muted small">{sw().values.length ? `${sw().values.length} value${sw().values.length === 1 ? "" : "s"}. ` : ""}Each value is solved from scratch, with every use of the parameters worked out again (sketch dimensions too); the monitors' final values make the table. The model itself is not changed.</p>
        <div class="swrun"><button class="btn pri" data-swrun disabled={sweeping() || running() || !sw().param || !sw().values.length} onClick={runSweep}>Run the sweep</button>
          <Show when={sweeping()}><button class="btn" data-swstop onClick={stopSweep}>Stop</button>
            <span class="swprog"><span style={{ width: `${pct()}%` }} /></span><span class="muted">{progress()?.done ?? 0} of {progress()?.total ?? 0}{progress()?.iteration ? `, iteration ${progress()!.iteration}` : ""}</span></Show></div>
      </Show>
    </section>
    <Show when={t() && t()!.rows.length}>
      <section class="pgcard"><h3>Results of the sweep of {t()!.param}<span class="grow" /><button class="btn sm" disabled={sweeping()} onClick={csv}>CSV</button></h3>
        <table class="tbl" data-table="sweep"><thead><tr><th class="n">{t()!.param}{pLab(t()!.kind) ? ` (${pLab(t()!.kind)})` : ""}</th><For each={t()!.monitor_names}>{(n, i) => <th class="n">{n}{pLab(kindOf(i())) ? ` (${pLab(kindOf(i()))})` : ""}</th>}</For><th>Solve</th></tr></thead>
          <tbody><For each={t()!.rows}>{r => <tr classList={{ bad: !r.converged }}><td class="n">{num(pTo(t()!.kind, r.value), 6)}</td>
            <For each={r.monitors}>{(v, i) => <td class="n">{v === null || !isFinite(v) ? "—" : num(pTo(kindOf(i()), v), 6)}</td>}</For>
            <td class="muted" title={r.message}>{r.converged ? `${r.iterations} it. · ${num(r.seconds, 2)} s` : r.message}</td></tr>}</For></tbody></table>
      </section>
      <For each={t()!.monitor_names}>{(n, i) => <section class="pgcard"><h3>{n} against {t()!.param}</h3>
        <LineChart cls="big" legend={false} name={`${n} against ${t()!.param}`} x={`${t()!.param}${pLab(t()!.kind) ? ` (${pLab(t()!.kind)})` : ""}`} y={`${n}${pLab(kindOf(i())) ? ` (${pLab(kindOf(i()))})` : ""}`} series={series(i())} /></section>}</For>
    </Show>
  </div>;
};
