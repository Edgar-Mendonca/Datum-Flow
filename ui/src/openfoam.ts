// OpenFOAM as an outside solver (0.2.14), the same way as SU2 (su2.ts): writing the case for
// OpenFOAM without running it, OpenFOAM's log, and File › Options › OpenFOAM's Find. The engine
// writes the case, runs OpenFOAM as a separate program and reads its answer back; the window only
// asks for these and says what came back.
import { createSignal } from "solid-js";
import { out, M, call, toast, opts } from "./store";
import { invoke } from "./api";
import { wire } from "./cmds";
import { setExternal } from "./su2";

/** The model is solved by OpenFOAM. */
export const byOpenFoam = () => out()?.m.solver.external === "openfoam";

/** What File › Options › OpenFOAM finds: "OpenFOAM v2406 at …", or why it was not found. */
export const [foamFound, setFoamFound] = createSignal<{ ok: boolean; text: string } | null>(null);
/** Ask the engine whether OpenFOAM is where `path` says (empty: DATUM_OPENFOAM, the PATH, the usual folders), and its version. */
export const findOpenFoam = async (path = opts().openfoam ?? "") => {
  try { setFoamFound({ ok: true, text: await invoke<string>("openfoam_info", { path }) }); }
  catch (e) { setFoamFound({ ok: false, text: String(e) }); }
  return foamFound();
};

/** Solve › Write OpenFOAM Case: the case in a folder you choose (constant/, system/, 0/), for running OpenFOAM yourself. */
export const writeOpenFoamCase = async () => {
  if (!out()) return;
  const dir = await call<string | null>("openfoam_export", { folder: null });
  if (dir) toast(`OpenFOAM case written to ${dir}: run simpleFoam in that folder (with OpenFOAM's environment set).`, true);
};

/** Solve › OpenFOAM Log: what OpenFOAM printed on its last run, saved as a text file. */
export const saveOpenFoamLog = async () => {
  const text = await call<string>("export_text", { what: "openfoam_log" });
  if (text === undefined) return;
  const p = await call<string | null>("save_file", { name: `${M().name} OpenFOAM log.txt`, data: text });
  if (p) toast(`Saved ${p}`, true);
};

/** The commands, wired once the window starts. */
export const initOpenFoam = () => {
  wire("solver_openfoam", () => setExternal("openfoam"));
  wire("openfoam_case", writeOpenFoamCase);
  wire("openfoam_log", saveOpenFoamLog);
};
