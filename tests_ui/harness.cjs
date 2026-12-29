// The UI tests' harness, shared with the guide's screenshots: the built window (ui/dist) served
// locally in Chromium, with the real model engine behind a bridge
// (crates/flow-cli/examples/bridge.rs --bridge) in place of the desktop shell. Edits, undo,
// examples and fluids are the engine's own; only the shell's parts (files, options, updates)
// are mocked.
const { chromium } = require("playwright");
const { spawn } = require("child_process");
const fs = require("fs"), http = require("http"), path = require("path"), readline = require("readline");
const root = path.join(__dirname, "../ui/dist");
const types = { ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".woff2": "font/woff2", ".woff": "font/woff", ".html": "text/html" };
const serve = (q, r) => {
  const f = path.join(root, q.url === "/" ? "index.html" : decodeURIComponent(q.url.split("?")[0]));
  fs.readFile(f, (e, b) => { if (e) { r.writeHead(404); return r.end(); } r.writeHead(200, { "content-type": types[path.extname(f)] ?? "application/octet-stream" }); r.end(b); });
};
// ---------- the engine bridge: one request per line, answers matched by id
const engine = spawn("cargo", ["run", "-q", "-p", "flow-cli", "--example", "bridge", "--", "--bridge"], { cwd: path.join(__dirname, ".."), stdio: ["pipe", "pipe", "inherit"] });
const waiting = new Map(); let nextId = 1;
readline.createInterface({ input: engine.stdout }).on("line", l => { try { const m = JSON.parse(l); waiting.get(m.id)?.(m); waiting.delete(m.id); } catch { /* not ours */ } });
const ask = (cmd, args) => new Promise(res => { const id = nextId++; waiting.set(id, res); engine.stdin.write(JSON.stringify({ id, cmd, args: args ?? {} }) + "\n"); });


/** Starts the server and the browser; `p` is a page with the shell mocked and the engine behind it. */
async function open(viewport = { width: 1440, height: 900 }, scale = 1) {
  const srv = http.createServer(serve);
  await new Promise(ok => srv.listen(0, ok));
  const url = `http://localhost:${srv.address().port}/`;
  const b = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
  const p = await b.newPage({ viewport, deviceScaleFactor: scale });
  const errors = [];
  p.on("pageerror", e => errors.push(e.message + " @ " + (e.stack ?? "").split("\n").slice(0, 4).join(" | ")));
  p.on("console", m => { if (m.type() === "error") errors.push(m.text()); });
  await p.exposeFunction("__bridge", ask);
  await p.addInitScript(() => {
    const opts = { autosave: 0, beta: false, theme: "light", openLast: false, units: "SI", snap: true, grid: true, map: "viridis", paper: "A4", landscape: true, company: "Test Works" };
    const shell = { options: () => opts, set_options: async a => { Object.assign(opts, a.opts); await window.__bridge("su2_paths", { exe: opts.su2 ?? "", folder: opts.su2Folder ?? "" }); await window.__bridge("openfoam_paths", { exe: opts.openfoam ?? "", folder: opts.openfoamFolder ?? "" }); return null; }, startup_file: () => null, recovery: () => null, recent: () => Object.keys(window.__files).map(f => ({ path: f, name: f.split("/").pop().replace(".dflow", ""), modified: "12-Nov-26 10:00" })), version: () => "test", autosave: () => null, quit: () => null,
      check_update: () => ({ current: "0.1.0", latest: "0.1.0", beta: false, available: false, notes: "## 0.1.0\n- The first release.", published: "2026-11-12", url: null, sums: null, size: 0, page: "" }),
      open_link: a => { window.__links.push(a.url); return null; }, save_file: a => `C:/Exports/${a.name}`, save_pdf: () => { throw "native-pdf-unavailable"; }, guide: () => "C:/Users/Test/Downloads/Datum Flow Guide.pdf", frames_target: a => `C:/Exports/${a.name}-0001.png`, save_frame: a => { (window.__frames ??= []).push(a); return `C:/Exports/frame-${a.k + 1}.png`; } };
    window.__links = []; window.__calls = []; window.__files = {}; window.__listeners = {};
    window.__TAURI__ = {
      core: { invoke: async (c, a) => {
        window.__calls.push([c, a]);
        if (c in shell) return shell[c](a ?? {});
        // The solver's worker thread and its events: the bridge answers in one go, and the
        // iterations are then delivered one by one, as the shell would.
        if (c === "solve_start") {
          const r = await window.__bridge("solve", window.__stopAfter ? { stop_after: window.__stopAfter } : {});
          if (r.err !== undefined) throw r.err;
          const emit = (e, payload) => (window.__listeners[e] ?? []).forEach(f => f({ payload }));
          (async () => { for (const pr of r.ok.progress) { await new Promise(ok => setTimeout(ok, window.__solveDelay ?? 15)); emit("solve-progress", pr); } emit("solve-done", { summary: r.ok.summary, error: null, out: r.ok.out }); })();
          return r.ok.summary.monitor_names;
        }
        if (c === "sweep_start") {
          const r = await window.__bridge("sweep", window.__stopAfter ? { stop_after: window.__stopAfter } : {});
          if (r.err !== undefined) throw r.err;
          const emit = (e, payload) => (window.__listeners[e] ?? []).forEach(f => f({ payload }));
          (async () => { for (const pr of r.ok.progress) { await new Promise(ok => setTimeout(ok, 15)); emit("sweep-progress", pr); } emit("sweep-done", r.ok.table ? { table: r.ok.table } : { error: r.ok.error }); })();
          return null;
        }
        if (c === "adapt_start") {
          const r = await window.__bridge("adapt", {});
          if (r.err !== undefined) throw r.err;
          const emit = (e, payload) => (window.__listeners[e] ?? []).forEach(f => f({ payload }));
          (async () => { for (const pr of r.ok.progress) { await new Promise(ok => setTimeout(ok, 15)); emit("adapt-progress", pr); } emit("adapt-done", r.ok.done); })();
          return null;
        }
        if (c === "solve_stop") return null;
        if (c === "verification" && window.__verification) return window.__verification;
        // Files: the tests keep "saved" files in the page, by path.
        if (c === "import_dxf") a = { scale: a.scale, text: window.__dxf ?? "" };
        // Solve › Write SU2 Case: the tests name the folder instead of picking one.
        if (c === "su2_export") a = { folder: window.__su2Folder ?? "" };
        if (c === "openfoam_export") a = { folder: window.__foamFolder ?? "" };
        if (c === "import_mesh") a = { scale: a.scale, text: window.__msh ?? "", path: window.__mshName ?? "C:/Meshes/test.msh" };
        if (c === "open") { if (!a?.path) return null; a = { path: a.path, text: window.__files[a.path] ?? "" }; }
        const r = await window.__bridge(c, a ?? {});
        if (r.err !== undefined) throw r.err;
        if (c === "set_options") return (await window.__bridge("state", {})).ok;
        return r.ok;
      } },
      event: { listen: async (e, f) => { (window.__listeners[e] ??= []).push(f); return () => {}; } },
    };
    window.print = () => { window.__printed = (window.__printed ?? 0) + 1; };
  });
  const close = async () => { await b.close(); srv.close(); engine.stdin.end(); engine.kill(); };
  return { b, p, url, errors, close };
}
module.exports = { open, ask, engine };
