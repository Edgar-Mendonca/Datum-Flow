// Hint cards over the view (from Datum Mesh 0.10.11): each has a × that closes it for now and a
// "Don't show again" that closes it for good (kept in this window's storage: a convenience,
// nothing in the model). Help › Show Hints Again brings them all back.
import { JSX, Show, createSignal } from "solid-js";

const KEY = "datum-flow-hints-off";
const read = (): string[] => { try { return JSON.parse(localStorage.getItem(KEY) ?? "[]"); } catch { return []; } };
const [off, setOff] = createSignal<string[]>(read());
/** Hints closed for now (until the window is opened again). */
const [closed, setClosed] = createSignal<string[]>([]);
const save = (v: string[]) => { setOff(v); try { localStorage.setItem(KEY, JSON.stringify(v)); } catch { /* storage off */ } };
/** Shows every hint again (Help › Show Hints Again). */
export const showHintsAgain = () => { save([]); setClosed([]); };
export const hintShown = (id: string) => !off().includes(id) && !closed().includes(id);

/** A hint card: a title, text and maybe a button; closable. `cls` places it. */
export const Hint = (p: { id: string; title: string; cls: string; children: JSX.Element }) => (
  <Show when={hintShown(p.id)}>
    <div class={`hint ${p.cls}`} data-hint={p.id}>
      <div class="hhead"><b>{p.title}</b><button class="x" title="Close this hint" onClick={() => setClosed([...closed(), p.id])}>×</button></div>
      {p.children}
      <button class="hoff" onClick={() => save([...off(), p.id])}>Don't show again</button>
    </div>
  </Show>
);
