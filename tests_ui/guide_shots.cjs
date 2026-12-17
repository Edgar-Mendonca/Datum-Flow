// Screenshots for the guide (docs/guide/img): the built window (ui/dist) with the tutorial model,
// meshed and solved by the real engine behind the bridge (tests_ui/harness.cjs), with numbered
// markers drawn on the page (from Datum Plan). Run: npm run build:ui && node tests_ui/guide_shots.cjs
const fs = require("fs"), path = require("path");
const { open } = require("./harness.cjs");
const out = path.join(__dirname, "../docs/guide/img");

(async () => {
  const { p, url, errors, close } = await open({ width: 1440, height: 900 }, 1.5);
  fs.mkdirSync(out, { recursive: true });
  const wait = ms => p.waitForTimeout(ms);
  const side = async v => { await p.click(`.side button[title^="${v}:"]`); await wait(600); };
  const tab = async t => { await p.click(`.tabs button:text-is('${t}')`); await wait(250); };
  const rb = async (t, l) => { await tab(t); await p.click(`.ribbon .rb:has-text("${l}")`); };
  /** Numbered markers: [selector or {x,y,width,height}, number, nth match, where]. */
  const mark = marks => p.evaluate(ms => {
    document.querySelectorAll(".gmark").forEach(e => e.remove());
    for (const [s, n, k, pos] of ms) {
      // "grp:Measure" is the ribbon group with that caption.
      const el = typeof s !== "string" ? null : s.startsWith("grp:") ? [...document.querySelectorAll(".ribbon .grp")].find(g => (g.querySelector(".cap")?.textContent ?? "").replace("?", "").trim().toLowerCase() === s.slice(4).toLowerCase()) : document.querySelectorAll(s)[k ?? 0];
      const r = el ? el.getBoundingClientRect() : s;
      if (!r || !r.width) continue;
      const box = document.createElement("div");
      box.className = "gmark";
      Object.assign(box.style, { position: "fixed", left: `${r.x - 3}px`, top: `${r.y - 3}px`, width: `${r.width + 6}px`, height: `${r.height + 6}px`, border: "3px solid #E4572E", borderRadius: "6px", zIndex: 99999, pointerEvents: "none", boxShadow: "0 0 0 2px rgba(255,255,255,.85)" });
      const dot = document.createElement("div");
      dot.textContent = n;
      // Outside the top-left corner; along the top edge when that corner is off the page; inside when both are.
      const where = pos ?? (r.y < 14 ? "in" : r.x < 14 ? "top" : "corner");
      const at = { corner: ["-14px", "-14px"], top: ["10px", "-14px"], right: [`${r.width + 10}px`, `${Math.min(r.height / 2 - 10, 40)}px`], in: ["6px", "6px"], below: ["0px", `${r.height + 10}px`] }[where];
      Object.assign(dot.style, { position: "absolute", left: at[0], top: at[1], width: "26px", height: "26px", borderRadius: "13px", background: "#E4572E", color: "#fff", font: "700 14px/26px 'IBM Plex Sans', sans-serif", textAlign: "center", boxShadow: "0 1px 3px rgba(0,0,0,.35)" });
      box.append(dot);
      document.body.append(box);
    }
  }, marks);
  const shot = async (name, marks = []) => { await mark(marks); await wait(200); await p.screenshot({ path: path.join(out, `${name}.png`) }); await mark([]); console.log("shot", name); };
  const solved = (ms = 300000) => p.waitForFunction(() => !document.querySelector(".sbusy") && !!document.querySelector(".srun b"), null, { timeout: ms });

  await p.goto(url);
  await p.waitForSelector(".bs .home");
  await wait(600);
  await p.addStyleTag({ content: "#toast, .toast { display: none !important } .hint { display: none !important }" });
  await shot("file", [[".bs .tiles .tile", 1, 0], ['[data-tile="tutorial"]', 2], [".recent.examples", 3], [".bs .card", 4]]);

  // The tutorial, on its Geometry view, with its note.
  await p.click('[data-tile="tutorial"]');
  await p.waitForSelector(".tour", { timeout: 20000 });
  await wait(800);
  await shot("tutorial", [[".tour", 1], [".tour .x", 2, 0, "in"]]);
  await p.click(".tour .x"); await wait(200);
  await shot("window", [[".ribbon", 1], [".side", 2, 0, "in"], [".tree", 3], [".viewwrap", 4, 0, "in"], [".insp", 5], [".stbar", 6], [".bottom", 7], [".status", 8, 0, "in"]]);

  // Geometry: the shapes in the tree, the rod selected.
  await side("Geometry");
  await p.click('.tree :text-is("Rod")').catch(() => {}); await wait(400);
  await shot("geometry", [["grp:Draw", 1], [".tree", 2], [".insp", 3]]);

  // Physics: the fluid and the boundaries, the rod's boundary selected.
  await side("Physics");
  await p.click('.tree :text-is("Water")').catch(() => {}); await wait(300);
  await shot("physics", [["grp:Fluid", 1], ["grp:Heat", 2], [".status .mode", 3, 1, "in"], ["grp:Boundaries", 4], [".insp", 5]]);

  // Mesh.
  await side("Mesh");
  await rb("Mesh", "Generate"); await p.waitForFunction(() => !!window.__meshDrawn || !!document.querySelector(".mq, .meshq, [data-quality]"), null, { timeout: 120000 }).catch(() => {});
  await wait(2500);
  await shot("mesh", [["grp:Mesh", 1], ["grp:Size", 2], [".insp", 2]]);

  // Solve, with the residuals and monitors.
  await side("Solve");
  await rb("Solve", "Solve"); await solved(); await wait(1200);
  await shot("solve", [["grp:Run", 1], [".bottom", 2]]);

  // Results: the temperature, particle paths and the line across the wake.
  await side("Results");
  await rb("Results", "Temperature"); await wait(500);
  await p.locator(".insp label:has-text(\"Streamlines\") input").uncheck(); await wait(1500);
  await shot("results", [["grp:Colour by", 1], ["grp:On top", 2], ["grp:Measure", 3], [".tree", 4]]);

  // The pages.
  await side("Values"); await wait(800);
  await shot("values", [[".pgview", 1, 0, "in"]]);
  await side("Plots"); await wait(1200);
  await shot("plots");
  await side("Sweep"); await wait(400);
  await p.click("[data-swrun]");
  await p.waitForFunction(() => document.querySelectorAll('[data-table="sweep"] tbody tr').length === 3 && !document.querySelector("[data-swstop]"), null, { timeout: 600000 });
  await wait(1200);
  await shot("sweep", [["[data-swparam]", 1], ["[data-swrun]", 2], ['[data-table="sweep"]', 3]]);
  await side("Checks"); await wait(800);
  await shot("checks");
  await side("Verify"); await wait(1500);
  await shot("verification");

  if (errors.length) console.log("window errors:", errors.slice(0, 5).join(" | "));
  await close();
})().catch(async e => { console.error(e); process.exit(1); });
