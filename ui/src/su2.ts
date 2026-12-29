// SU2 as an outside solver (0.2.13): the choice of solver, writing the case for SU2 without
// running it, and SU2's log. The engine writes the case, runs SU2 as a separate program and reads
// its answer back; the window only asks for these and says what came back.
import { createSignal } from "solid-js";
import { out, M, act, call, toast, opts, running } from "./store";
import { invoke } from "./api";
import { wire } from "./cmds";

/** The model is solved by SU2. */
export const bySu2 = () => out()?.m.solver.external === "su2";

/** The model is solved by an outside program (SU2 or OpenFOAM). */
export const byOutside = () => (out()?.m.solver.external ?? "own") !== "own";

/** Solve › Solver: Datum Flow's own solver, SU2 or OpenFOAM (separate programs). */
export const setExternal = (v: "own" | "su2" | "openfoam") => {
  if (running()) return toast("A solve is running: stop it first.");
  return act({ op: "set_solver", solver: { ...M().solver, external: v } });
};

/** What File › Options › SU2 finds: "SU2 8.3.0 at …", or why it was not found. */
export const [su2Found, setSu2Found] = createSignal<{ ok: boolean; text: string } | null>(null);
/** Ask the engine whether SU2 is where `path` says (empty: DATUM_SU2, then the PATH), and its version. */
export const findSu2 = async (path = opts().su2 ?? "") => {
  try { setSu2Found({ ok: true, text: await invoke<string>("su2_info", { path }) }); }
  catch (e) { setSu2Found({ ok: false, text: String(e) }); }
  return su2Found();
};

/** Solve › Write SU2 Case: the case in a folder you choose (mesh.su2, case.cfg, inlet.dat), for running SU2 yourself. */
export const writeSu2Case = async () => {
  if (!out()) return;
  const dir = await call<string | null>("su2_export", { folder: null });
  if (dir) toast(`SU2 case written to ${dir}: run SU2_CFD case.cfg in that folder.`, true);
};

/** Solve › SU2 Log: what SU2 printed on its last run, saved as a text file. */
export const saveSu2Log = async () => {
  const text = await call<string>("export_text", { what: "su2_log" });
  if (text === undefined) return;
  const p = await call<string | null>("save_file", { name: `${M().name} SU2 log.txt`, data: text });
  if (p) toast(`Saved ${p}`, true);
};

/** The commands, wired once the window starts. */
export const initSu2 = () => {
  wire("solver_own", () => setExternal("own"));
  wire("solver_su2", () => setExternal("su2"));
  wire("su2_case", writeSu2Case);
  wire("su2_log", saveSu2Log);
};
