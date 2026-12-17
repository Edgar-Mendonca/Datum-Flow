// The tutorial notes (from Datum Plan's tour): a model can carry one note per view (`model.tour`);
// the note of the view shown sits at the bottom right, with Back and Next through the views.
import { For, Show, createSignal } from "solid-js";
import { out, view, View, toast } from "./store";
import { C } from "./cmds";
import { openView } from "./side";

const KEY = "datum.flow.tourOff";
const read = () => { try { return localStorage.getItem(KEY) === "1"; } catch { return false; } };
export const [tourOff, setTourOffRaw] = createSignal(read());
export const setTourOff = (v: boolean) => { setTourOffRaw(v); try { localStorage.setItem(KEY, v ? "1" : "0"); } catch { /* private window */ } };
/** The views a note can belong to, in the sidebar's order (crates/flow-core/src/model.rs TOUR_VIEWS). */
const VIEWS: [View, string][] = [["geometry", "Geometry"], ["physics", "Physics"], ["mesh", "Mesh"], ["solve", "Solve"], ["results", "Results"], ["values", "Values"], ["plots", "Plots"], ["sweep", "Sweep"], ["checks", "Checks"], ["verification", "Verification"]];
const notes = () => (out()?.m.tour ?? null) as Record<string, string> | null;
export const hasTour = () => !!notes() && Object.keys(notes()!).length > 0;

/** Help › Tutorial: opens the guided example, notes on. */
export const tutorial = async () => {
  await C.newModel("tutorial");
  if (out()?.m.name.startsWith("Tutorial")) { setTourOff(false); openView("geometry"); toast("The tutorial is open. Follow the note at the bottom right through every view.", true); }
};
/** Help › Tutorial Notes: show or hide them. */
export const toggleTour = () => { if (!hasTour()) return toast("This model has no tutorial notes. Help › Tutorial opens the guided example."); setTourOff(!tourOff()); };

export const TourCard = () => {
  const list = () => VIEWS.filter(([k]) => notes()?.[k]);
  const at = () => list().findIndex(([k]) => k === view());
  const go = (d: number) => { const l = list(), k = at(); const n = l[k < 0 ? 0 : (k + d + l.length) % l.length]; if (n) openView(n[0]); };
  const text = () => notes()?.[view()] ?? "";
  return (
    <Show when={!tourOff() && text()}>
      <aside class="tour noprint" role="note" aria-label="Tutorial note">
        <header><b>Tutorial · {list()[at()]?.[1] ?? "This view"}</b><span class="muted">{at() + 1} of {list().length}</span><button class="x" title="Hide the tutorial notes (Help › Tutorial Notes shows them again)" onClick={() => setTourOff(true)}>×</button></header>
        <div class="tbody"><For each={text().split("\n\n")}>{para => para.startsWith("• ")
          ? <ul><For each={para.split("\n")}>{li => <li>{li.replace(/^• /, "")}</li>}</For></ul>
          : <p>{para}</p>}</For></div>
        <footer><button class="btn sm" onClick={() => go(-1)}>‹ Back</button><span class="grow" /><button class="btn sm pri" onClick={() => go(1)}>{at() === list().length - 1 ? "Start again" : "Next ›"}</button></footer>
      </aside>
    </Show>
  );
};
