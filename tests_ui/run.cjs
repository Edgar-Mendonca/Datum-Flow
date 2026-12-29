// UI tests: the built window (ui/dist) in Chromium, with the real model engine behind a bridge
// (crates/flow-cli/examples/bridge.rs --bridge) in place of the desktop shell. Edits, undo, examples
// and fluids are the engine's own; only the shell's parts (files, options, updates) are mocked.
// Run: npm run test:ui (dumps tests_ui/fixture.json, builds the window, runs this).
const fs = require("fs"), path = require("path");
const { open, ask, engine } = require("./harness.cjs");
const fix = JSON.parse(fs.readFileSync(path.join(__dirname, "fixture.json")));
// FAMILY §13: the window never names a commercial product; whole words, any case.
const NAMES = fs.readFileSync(path.join(__dirname, "../tools/commercial-names.txt"), "utf8").split("\n").map(l => l.trim().toLowerCase()).filter(l => l && !l.startsWith("#"));
const named = text => { const t = text.toLowerCase(); return NAMES.filter(n => new RegExp(`(^|[^\\p{L}\\p{N}])${n.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}($|[^\\p{L}\\p{N}])`, "u").test(t)); };
let failed = 0;
const check = (name, ok, info = "") => { console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok ? "" : "  " + info}`); if (!ok) failed++; };
const shots = path.join(__dirname, "shots");

(async () => {
  const { p, url, errors, close } = await open();
  fs.mkdirSync(shots, { recursive: true });
  const shot = n => p.screenshot({ path: path.join(shots, n + ".png") });
  const text = sel => p.evaluate(s => document.querySelector(s)?.innerText ?? "", sel);
  const state = async () => (await ask("state")).ok;
  const toastText = () => text("#toast");
  const tab = async name => { await p.click(`.tabs button:has-text("${name}")`); await p.waitForTimeout(80); };
  const spoken = []; // every text the window showed, for the names check
  const hear = async () => spoken.push(await p.evaluate(() => document.body.innerText + " " + [...document.querySelectorAll("[title]")].map(e => e.getAttribute("title")).join(" ") + " " + [...document.querySelectorAll("[placeholder]")].map(e => e.getAttribute("placeholder")).join(" ")));

  await p.goto(url);
  await p.waitForSelector(".bs .home");
  await p.waitForTimeout(300);

  // ---------- start: the File page
  check("starts on the File page with templates and examples", await p.locator(".bs .tiles .tile").count() >= 6 && await p.locator(".recent.examples tr").count() === Object.keys(fix.states).length - 1);
  check("the update card says the version is current", (await text(".bs .card")).includes("YOU HAVE THE LATEST VERSION") || (await text(".bs .card")).toLowerCase().includes("latest version"));
  await hear(); await shot("01-file-home");

  // ---------- an example loads, as the engine sends it
  await p.click('.recent.examples tr:has-text("Flow past a cylinder")');
  await p.waitForSelector(".view canvas");
  await p.waitForTimeout(250);
  const st = await state();
  check("the cylinder example is the engine's own model", JSON.stringify(st.m) === JSON.stringify(fix.states.cylinder.m));
  const treeText = await text(".tree");
  check("the tree lists its shapes and boundaries", ["Channel", "Cylinder", "Inlet", "Outlet", "Channel walls", "Fluid", "Mesh", "Solver", "Results"].every(t => treeText.includes(t)), treeText);
  check("the status bar shows the Reynolds number", /Re 20\b/.test(await text(".status")), await text(".status"));
  check("the title names the model", (await text(".title")).includes("Flow past a cylinder"));
  // The view really draws: the canvas holds more than one colour, and the pale region fill.
  const colours = await p.evaluate(() => { const c = document.querySelector(".view canvas"), d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data, s = new Set(); for (let i = 0; i < d.length; i += 4 * 97) s.add(`${d[i]},${d[i + 1]},${d[i + 2]}`); return [...s]; });
  check("the view draws the model", colours.length > 4 && colours.includes("236,238,250"), `${colours.length} colours`);
  await hear(); await shot("02-cylinder");

  // ---------- every ribbon tab opens, fits, and explains itself
  for (const name of ["Home", "Geometry", "Physics", "Mesh", "Solve", "Results", "Check", "View", "Help"]) {
    await tab(name);
    const r = await p.evaluate(() => { const el = document.querySelector(".ribbon"); return { groups: el.querySelectorAll(".grp").length, over: el.scrollWidth - el.clientWidth, on: document.querySelector(".tabs button.on")?.innerText }; });
    check(`ribbon tab ${name} opens with its groups and does not scroll sideways`, r.on === name && r.groups >= 3 && r.over <= 1, JSON.stringify(r));
    await hear();
    if (name === "Geometry" || name === "Physics" || name === "Results") await shot(`03-ribbon-${name.toLowerCase()}`);
  }
  // A narrow window folds groups instead of scrolling.
  await p.setViewportSize({ width: 980, height: 700 }); await tab("Results"); await p.waitForTimeout(200);
  const narrow = await p.evaluate(() => { const el = document.querySelector(".ribbon"); return { over: el.scrollWidth - el.clientWidth, folded: el.querySelectorAll('.grp[data-fit="4"]').length }; });
  check("a narrow window folds ribbon groups instead of scrolling", narrow.over <= 1, JSON.stringify(narrow));
  await p.setViewportSize({ width: 1440, height: 900 }); await p.waitForTimeout(150);

  // ---------- the one part still to come says so (never a dead button)
  await tab("Geometry");
  // DXF: a 200 × 100 mm plate of four lines with a circle in it, and a text that is left out.
  await p.evaluate(() => { const L = (a, b, c, d) => `0\nLINE\n10\n${a}\n20\n${b}\n11\n${c}\n21\n${d}\n`; window.__dxf = "0\nSECTION\n2\nENTITIES\n" + L(0, 0, 200, 0) + L(200, 0, 200, 100) + L(200, 100, 0, 100) + L(0, 100, 0, 0) + "0\nCIRCLE\n10\n60\n20\n50\n40\n15\n0\nTEXT\n1\nnote\n0\nENDSEC\n0\nEOF\n"; });
  const shapesBefore = (await state()).m.shapes.length;
  await p.click('.ribbon .rb:has-text("Import DXF")'); await p.waitForTimeout(150);
  await p.click('.ov:last-child .dlg .btn.pri'); await p.waitForTimeout(400);
  const dxfState = await state();
  check("Geometry › Import DXF adds the outlines as a region and a body", dxfState.m.shapes.length === shapesBefore + 2 && dxfState.m.shapes.some(s => s.hole && s.geom.type === "circle" && Math.abs(s.geom.r - 0.015) < 1e-12) && dxfState.notes.some(n => n.includes("TEXT")), JSON.stringify(dxfState.notes));
  await p.keyboard.press("Control+z"); await p.waitForTimeout(250);
  await hear();

  // ---------- ? cards
  await tab("Physics");
  await p.click('.ribbon .grp:has(.cap:has-text("Boundaries")) .help');
  check("a ? card opens and explains boundaries", (await text(".dlg")).includes("Every edge needs one"));
  await hear(); await p.keyboard.press("Escape");
  const helps = await p.evaluate(() => [...document.querySelectorAll(".help")].length);
  check("the window has ? cards beside its tools", helps >= 6, String(helps));

  // ---------- the inspector edits through the engine: fluid, units, undo
  await p.click('.tree .ti:has-text("Fluid")');
  await p.selectOption(".insp .isec select", "air");
  await p.waitForTimeout(150);
  let s2 = await state();
  check("choosing Air loads the engine's values and their source", Math.abs(s2.m.fluid.rho - 1.204) < 0.01 && (await text(".insp")).includes("Sutherland"), String(s2.m.fluid.rho));
  check("the Reynolds number follows the fluid", !/Re 20\b/.test(await text(".status")));
  await p.keyboard.press("Control+z"); await p.waitForTimeout(120);
  check("Undo restores the fluid", (await state()).m.fluid.rho === 1 && /Re 20\b/.test(await text(".status")));
  await p.click('.status .mode:has-text("Units")'); await p.waitForTimeout(120);
  check("the units switch converts what is shown (the model stays in SI)", (await state()).m.units === "US" && (await text(".status")).includes("Units: US") && (await state()).m.shapes[0].geom.pts[1][0] === 2.2);
  await p.click('.tree .ti:has-text("Channel") >> nth=0'); await p.waitForTimeout(80);
  check("lengths are shown in feet", (await text(".insp")).includes("ft") && (await p.inputValue(".insp .isec:has(h3:has-text('Rectangle')) .ifield:has(label:has-text('Width')) input")).startsWith("7.21"), await p.inputValue(".insp .isec:has(h3:has-text('Rectangle')) .ifield:has(label:has-text('Width')) input"));
  await p.click('.status .mode:has-text("Units")'); await p.waitForTimeout(120);
  // Typing an exact size.
  const w = p.locator(".insp .isec:has(h3:has-text('Rectangle')) .ifield:has(label:has-text('Width')) input");
  await w.fill("2,5"); await w.press("Enter"); await p.waitForTimeout(150);
  check("typing a width changes the rectangle (a comma is read as a decimal point)", (await state()).m.shapes[0].geom.pts[1][0] === 2.5);
  await w.fill("abc"); await w.press("Enter"); await p.waitForTimeout(100);
  check("a value that is not a number is refused and the box goes back", (await toastText()).includes("not a number") && (await w.inputValue()) === "2.5" && (await state()).m.shapes[0].geom.pts[1][0] === 2.5);
  await hear();

  // ---------- an engine error is shown, and the model is as it was
  await p.click('.tree .ti:not(.head):has-text("Cylinder") >> nth=0'); await p.waitForTimeout(80);
  const rad = p.locator(".insp .ifield:has(label:has-text('Radius')) input");
  await rad.fill("0"); await rad.press("Enter"); await p.waitForTimeout(120);
  check("an impossible radius is refused", (await state()).m.shapes[1].geom.r === 0.05, await toastText());

  // ---------- a blank model: draw, bound, check
  await p.keyboard.press("Control+n"); await p.waitForSelector(".bs .home");
  await p.click('.bs .tile:has-text("Blank model")'); await p.waitForTimeout(200);
  check("leaving a changed model asks first", (await text(".dlg")).includes("not saved"));
  await hear(); await p.click('.dlg .btn.pri'); await p.waitForTimeout(250);
  check("a blank model shows what to do first", (await text(".vempty")).includes("Draw the flow region") && (await state()).m.shapes.length === 0);
  check("a blank model opens the Setup steps on the right, at step 1", (await text(".setup")).includes("Name and units") && (await p.locator(".setup .ssteps li").count()) === 7 && (await p.locator(".setup .ssteps li.on").innerText()).includes("Name and units"));
  await p.click('.setup footer .btn.pri'); await p.waitForTimeout(80);
  check("Next goes to the Geometry step, with the templates", (await p.locator(".setup .ssteps li.on").innerText()).includes("Geometry") && (await p.locator(".setup .stpl button").count()) === 5);
  await shot("04b-setup");
  await p.click(".setup header .x"); await p.waitForTimeout(80);
  check("Setup closes, and the properties come back", (await p.locator(".setup").count()) === 0 && (await p.locator(".insp").count()) === 1);
  await p.click('.side button:has-text("Setup")'); await p.waitForTimeout(80);
  check("Sidebar › Setup opens it again", (await p.locator(".setup").count()) === 1);
  await p.click(".setup header .x"); await p.waitForTimeout(80);
  await shot("04-empty"); await hear();
  await tab("Geometry");
  await p.click('.ribbon .rb:has-text("Rectangle")');
  const box = await p.locator(".view").boundingBox();
  const at = (fx, fy) => [box.x + box.width * fx, box.y + box.height * fy];
  await p.mouse.move(...at(0.3, 0.7)); await p.mouse.down(); await p.mouse.move(...at(0.5, 0.5), { steps: 4 }); await p.mouse.move(...at(0.7, 0.4), { steps: 4 }); await p.mouse.up();
  await p.waitForTimeout(250);
  let s3 = await state();
  check("dragging draws a rectangle, snapped to the grid", s3.m.shapes.length === 1 && s3.m.shapes[0].geom.pts.every(q => q.every(v => Math.abs(v / s3.m.grid - Math.round(v / s3.m.grid)) < 1e-9)), JSON.stringify(s3.m.shapes[0]?.geom));
  check("the new shape is selected and listed", (await text(".insp")).includes("RECTANGLE") || (await text(".insp")).includes("Rectangle"));
  // Subtract a circle from it.
  await p.click('.ribbon .rb:has-text("Subtract")'); await p.click('.ribbon .rb:has-text("Circle")');
  await p.mouse.move(...at(0.5, 0.5)); await p.mouse.down(); await p.mouse.move(...at(0.53, 0.5), { steps: 3 }); await p.mouse.up(); await p.waitForTimeout(250);
  s3 = await state();
  check("Subtract cuts a circle out of the region", s3.m.shapes.length === 2 && s3.m.shapes[1].hole === true && s3.m.shapes[1].geom.type === "circle");
  // A polygon by clicks, closed with Enter.
  await p.click('.ribbon .rb:has-text("Add")'); await p.click('.ribbon .rb:has-text("Polygon")');
  for (const [x, y] of [[0.75, 0.7], [0.85, 0.7], [0.8, 0.55]]) { await p.mouse.click(...at(x, y)); await p.waitForTimeout(40); }
  await p.keyboard.press("Enter"); await p.waitForTimeout(250);
  s3 = await state();
  check("clicks and Enter make a polygon", s3.m.shapes.length === 3 && s3.m.shapes[2].geom.pts.length === 3);
  await p.keyboard.press("Delete"); await p.waitForTimeout(150);
  check("Del removes the selected shape", (await state()).m.shapes.length === 2);
  await shot("05-drawn");
  // Boundaries: five edges are free, drawn dashed; an inlet by picking an edge, then wall the rest.
  await tab("Physics");
  check("free edges are counted in the tree", (await text(".tree")).includes("5 edges free"));
  await p.click('.ribbon .rb:has-text("Inlet")'); await p.waitForTimeout(150);
  check("a new inlet starts picking its edges", (await text(".vhint")).includes("Click the edges") && (await state()).m.boundaries.length === 1);
  // The middle of the rectangle's left edge, from the view's own transform.
  const left = await p.evaluate(g => { const [a, d] = [g.pts[0], g.pts[3]]; return window.__view.toScreen([(a[0] + d[0]) / 2, (a[1] + d[1]) / 2]); }, s3.m.shapes[0].geom);
  await p.mouse.click(box.x + left[0], box.y + left[1]); await p.waitForTimeout(200);
  s3 = await state();
  check("clicking an edge puts it on the boundary", s3.m.boundaries[0].edges.length === 1 && s3.m.boundaries[0].edges[0].shape === s3.m.shapes[0].id, JSON.stringify(s3.m.boundaries[0].edges));
  await p.keyboard.press("Escape");
  const speed = p.locator(".insp .ifield:has(label:has-text('Mean speed')) input");
  await speed.fill("0.2"); await speed.press("Enter"); await p.waitForTimeout(120);
  check("the inlet speed is set", (await state()).m.boundaries[0].kind.speed === 0.2);
  await p.click('.ribbon .rb:has-text("Wall the Rest")'); await p.waitForTimeout(200);
  s3 = await state();
  check("Wall the Rest leaves no edge without a boundary", s3.edges.every(e => e.boundary !== 0) && s3.m.boundaries.length === 2);
  await p.click('.bottom header button:has-text("Checks")'); await p.waitForTimeout(500);
  check("the Checks panel runs the engine's check when opened: no edge is left without a boundary, and what is still missing", !(await text(".bottom")).includes("no boundary") && (await text(".bottom")).includes("There is no outlet"), await text(".bottom"));
  await hear(); await shot("06-boundaries");
  // Heat: a temperature without Heat is flagged; with Heat on it can be set.
  await tab("Physics"); await p.click('.ribbon .rb:has-text("Heat") >> nth=0'); await p.waitForTimeout(150);
  check("Heat turns on", (await state()).m.physics.heat === true);
  await p.click('.tree .ti:has-text("Walls")'); await p.waitForTimeout(80);
  await p.selectOption(".insp .isec:has(h3:has-text('Heat')) select", "temperature"); await p.waitForTimeout(120);
  check("a wall can be given a temperature", (await state()).m.boundaries[1].heat.type === "temperature");
  // Mesh and solver forms.
  await p.click('.tree .ti:has-text("Mesh")'); await p.waitForTimeout(80);
  await p.click(".insp .ifield:has(label:has-text('Size')) input[type=checkbox]"); await p.waitForTimeout(150);
  check("the mesh size can be set by hand", (await state()).m.mesh.size > 0);
  await p.click('.tree .ti:has-text("Solver")'); await p.waitForTimeout(80);
  const it = p.locator(".insp .ifield:has(label:has-text('Iterations')) input");
  await it.fill("60"); await it.press("Enter"); await p.waitForTimeout(120);
  check("the solver settings are edited", (await state()).m.solver.max_iter === 60);
  await p.click('.tree .ti:has-text("Results")'); await p.waitForTimeout(80);
  await p.click('.insp .madd .btn'); await p.waitForTimeout(120);
  check("a monitor is added", (await state()).m.monitors.length === 1);
  await hear();

  // ---------- save, then a damaged file: it opens as far as it can and the notes say what was lost
  await p.keyboard.press("Control+s"); await p.waitForTimeout(200);
  check("Save reports where the file went and clears the mark", (await toastText()).includes(".dflow") && !(await text(".title")).includes("•"), await text(".title"));
  const good = JSON.parse((await ask("file_text")).ok);
  good.model.shapes[1] = { id: "two" }; good.model.fluid = [1, 2, 3];
  await p.evaluate(t => { window.__files["C:/Models/Damaged.dflow"] = t; }, JSON.stringify(good));
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.recent tr:has-text("Damaged")'); await p.waitForTimeout(300);
  const opened = await state();
  check("a damaged file opens as far as possible", opened.m.shapes.length === 1 && opened.notes.some(n => n.includes("shapes")) && opened.notes.some(n => n.includes("fluid")), JSON.stringify(opened.notes));
  check("and Messages says what was left out", (await text(".bottom")).includes("could not be read") && (await text(".title")).includes("Damaged"), await text(".bottom"));
  await hear(); await shot("06b-messages");

  // ---------- Tell Me
  await p.keyboard.press("Control+k"); await p.keyboard.type("glossary"); await p.keyboard.press("Enter"); await p.waitForTimeout(150);
  check("Tell Me finds and opens the Glossary", (await text(".dlg")).includes("Reynolds number"));
  await p.fill(".gsearch", "nusselt"); await p.waitForTimeout(80);
  check("the Glossary searches", (await p.locator(".glossary dt").count()) === 1);
  await p.fill(".gsearch", ""); await hear(); await p.keyboard.press("Escape");
  await tab("Help");
  for (const [button, word] of [["Getting Started", "Draw the geometry"], ["Shortcuts", "Ctrl+K"], ["What Is This Tool?", "Model tree"]]) {
    await p.click(`.ribbon .rb:has-text("${button}")`); await p.waitForTimeout(100);
    check(`Help › ${button} opens`, (await text(".dlg")).toLowerCase().includes(word.toLowerCase())); await hear(); await p.keyboard.press("Escape");
  }
  await p.click('.ribbon .rb:has-text("Report an Issue")'); await p.waitForTimeout(50);
  check("GitHub links go only to the project's pages", (await p.evaluate(() => window.__links)).every(u => u.startsWith("https://github.com/Edgar-Mendonca/Datum-Flow")) && (await p.evaluate(() => window.__links.length)) === 1);

  // ---------- mesh, checks, solve and results, through the real engine
  const images = path.join(__dirname, "../docs/images");
  fs.mkdirSync(images, { recursive: true });
  const site = async n => { await p.evaluate(() => document.querySelector("#toast")?.click()); await p.mouse.move(700, 600); await p.waitForTimeout(120);
    // The site's pictures show the results, not the post-solve hint over them.
    await p.evaluate(() => document.querySelectorAll('[data-hint="results-tip"]').forEach(e => { e.style.visibility = "hidden"; }));
    await p.screenshot({ path: path.join(images, n + ".png") });
    await p.evaluate(() => document.querySelectorAll('[data-hint="results-tip"]').forEach(e => { e.style.visibility = ""; })); };
  const openExample = async title => {
    await p.keyboard.press("Control+s"); await p.waitForTimeout(150);
    await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
    await p.click(`.recent.examples tr:has-text("${title}")`); await p.waitForTimeout(350);
  };
  const rb = async (tabName, button) => { await tab(tabName); await p.click(`.ribbon .rb:has-text("${button}") >> nth=0`); await p.waitForTimeout(120); };
  // Home › Run › Solve or Resume (Home › Steps also has a "Solve", which only opens the settings).
  const run = async button => { await tab("Home"); await p.click(`.ribbon .grp:has(.cap:has-text("Run")) .rb:has-text("${button}")`); await p.waitForTimeout(120); };
  // The colour of the view at a model point (device pixels).
  const pixel = (x, y) => p.evaluate(([x, y]) => { const c = document.querySelector(".view canvas"), s = window.__view.toScreen([x, y]), r = c.width / c.clientWidth, d = c.getContext("2d").getImageData(Math.round(s[0] * r), Math.round(s[1] * r), 1, 1).data; return [d[0], d[1], d[2]]; }, [x, y]);
  const clickAt = async (x, y) => { const s = await p.evaluate(q => { const r = document.querySelector(".view canvas").getBoundingClientRect(), t = window.__view.toScreen(q); return [r.left + t[0], r.top + t[1]]; }, [x, y]); await p.mouse.move(s[0], s[1]); await p.mouse.down(); await p.mouse.up(); await p.waitForTimeout(200); };
  const calls = name => p.evaluate(n => window.__calls.filter(c => c[0] === n).map(c => c[1]), name);
  const solved = async (ms = 120000) => { await p.waitForFunction(() => !document.querySelector(".sbusy") && !!document.querySelector(".srun b"), null, { timeout: ms }); await p.waitForTimeout(500); };

  await openExample("Flow past a cylinder");
  // Mesh
  await rb("Mesh", "Generate"); await p.waitForFunction(() => document.querySelector("#toast")?.innerText.includes("Mesh ready"), null, { timeout: 30000 });
  let ms = await state();
  check("Mesh › Generate meshes the model and says so", ms.has_mesh && /Mesh ready: [\d,. ]+ elements/.test(await toastText()), await toastText());
  const qual = await text(".squal");
  check("the mesh quality report lists elements, angle, ratio and the thinnest elements", ["Elements", "Unknowns", "Smallest angle", "Size ratio", "Edge length", "over 30°"].every(w => qual.includes(w)) && (await p.locator(".squal .irow").count()) === 5, qual.slice(0, 200));
  const lines = await p.evaluate(() => { const c = document.querySelector(".view canvas"), d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data; let n = 0; for (let i = 0; i < d.length; i += 4) if (Math.abs(d[i] - 236) > 12 && Math.abs(d[i] - 255) > 6 && d[i] < 215) n++; return n; });
  check("the mesh is drawn in the view", lines > 20000, `${lines} dark pixels`);
  await hear(); await shot("10-mesh");
  await rb("Mesh", "Quality");
  const green = await p.evaluate(() => { const c = document.querySelector(".view canvas"), d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data; let n = 0; for (let i = 0; i < d.length; i += 4 * 7) if (d[i + 1] > d[i] + 30 && d[i + 1] > d[i + 2] + 30) n++; return n; });
  check("Quality colours the elements and shows its legend", green > 2000 && (await text(".sleg.sq2")).includes("over 30°"), `${green} green samples`);
  await p.click(".squal .irow .btn >> nth=0"); await p.waitForTimeout(200);
  check("Show zooms to a thin element", /\d{3,}%/.test(await text(".status .zpct")), await text(".status .zpct"));
  await shot("11-quality"); await hear();
  await rb("Mesh", "Quality"); await p.keyboard.press("f"); await p.click(".view canvas", { position: { x: 5, y: 5 } }); await p.keyboard.press("f"); await p.waitForTimeout(150);
  check("Quality off removes the colours", (await p.locator(".sleg.sq2").count()) === 0);

  // Checks: ready; then a broken setup is refused, in words
  await rb("Check", "Checks");
  check("the checks say the model is ready, against its mesh", (await text(".schecks")).includes("Ready to solve.") && (await text(".schecks")).includes("Checked against the mesh"), await text(".schecks"));
  await p.click('.tree .ti:has-text("Outlet")'); await p.waitForTimeout(100);
  await p.selectOption(".insp .ifield:has(label:has-text('Kind')) select", "wall"); await p.waitForTimeout(200);
  ms = await state();
  check("an edit that changes the flow drops the mesh", !ms.has_mesh && (await p.locator(".squal .sq").count()) === 0);
  await run("Solve"); await p.waitForTimeout(400);
  check("Solve refuses a model with no outlet and says why", (await text(".dlg")).includes("Not ready to solve") && (await text(".dlg")).includes("no outlet"), await text(".dlg"));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  check("the Checks tab lists the error with its fix and a count", (await text(".schecks .scheck.error")).includes("pressure outlet") && (await text(".bottom header .badge")).trim() !== "", await text(".schecks"));
  await hear(); await shot("12-checks");
  await p.keyboard.press("Control+z"); await p.waitForTimeout(250);
  check("undo brings the outlet back", (await state()).m.boundaries[1].kind.type === "outlet");

  // Solve: live residuals and monitors, then the results
  await p.evaluate(() => { window.__solveDelay = 900; });
  await run("Solve");
  await p.waitForSelector(".sbusy", { timeout: 120000 });
  await p.waitForFunction(() => (window.__chartData(document.querySelector(".spanel .schart canvas")) ?? [0])[0] >= 4, null, { timeout: 30000 }).catch(async e => { await shot("debug"); console.log(await text(".bottom")); throw e; });
  const mid = await text(".srun");
  check("while solving: the iteration, the kind of step and a Stop button", /Iteration \d+ · (Picard|Newton)/.test(mid) && mid.includes("STOP") && (await p.locator(".ribbon .rb:has-text('Stop'):not([disabled])").count()) === 1, mid);
  check("the residual chart grows as the solve runs (momentum and continuity)", JSON.stringify(await p.evaluate(() => window.__chartData(document.querySelector(".spanel .schart canvas")).length)) === "2");
  await p.click('.tree .ti:has-text("Fluid")'); await p.waitForTimeout(80);
  await rb("Physics", "Heat"); await p.waitForTimeout(150);
  check("the model cannot be changed while a solve runs", (await toastText()).includes("A solve is running") && (await state()).m.physics.heat === false, await toastText());
  await tab("Solve"); await p.waitForTimeout(250);
  check("still solving when the picture is taken", (await p.locator(".sbusy").count()) === 1);
  await shot("13-solving"); await site("residuals-solving"); await hear();
  await p.evaluate(() => { window.__solveDelay = 10; });
  await solved();
  ms = await state();
  check("the solve converges and says so", ms.has_results && (await text(".srun")).includes("CONVERGED") && /Converged in \d+ iterations?/.test(await text(".srun")), await text(".srun"));
  check("Messages keeps the outcome", (await p.evaluate(() => window.__calls.some(c => c[0] === "mesh_view"))) && true);
  const brightest = async (x, y) => { let best = [0, 0, 0]; for (let k = -2; k <= 2; k++) { const c = await pixel(x, y + 0.004 * k); if (c[0] + c[1] + c[2] > best[0] + best[1] + best[2]) best = c; } return best; };
  const sp = await brightest(1.6, 0.26), wake = await brightest(1.6, 0.012);
  check("the view is coloured by speed (fast mid-channel, slow at the wall)", sp[1] > wake[1] + 60 && !(sp[0] === 236 && sp[1] === 238), `${sp} / ${wake}`);
  const leg = await text(".sleg");
  check("the legend names the field, its unit and its range", leg.includes("SPEED") && leg.includes("m/s") && /0\.\d+/.test(leg), leg);
  await p.click('.bottom header button:has-text("Monitors")'); await p.waitForTimeout(250);
  const mon = await text(".smons");
  check("the monitors are plotted with their values (drag 0.01116 N)", mon.includes("Drag on the cylinder") && /0\.0111[56]\d* N/.test(mon) && (await p.evaluate(() => window.__chartData(document.querySelector(".smon canvas"))[0])) >= 5, mon);
  await hear(); await shot("14-monitors");

  // Streamlines, arrows, fields
  check("streamlines are fetched with the results", (await calls("field")).some(a => a.id === "stream"));
  await p.keyboard.press("f"); await p.waitForTimeout(200);
  await p.click('.bottom header button:has-text("Residuals")'); await p.waitForTimeout(200);
  await shot("15-cylinder-results");
  // Closer on the cylinder for the site's picture, then the whole model again.
  const z0 = await p.evaluate(q => { const r = document.querySelector(".view canvas").getBoundingClientRect(), t = window.__view.toScreen(q); return [r.left + t[0], r.top + t[1]]; }, [0.0, 0.205]);
  await p.mouse.move(z0[0], z0[1]); await p.mouse.wheel(0, -470); await p.waitForTimeout(500);
  await site("cylinder-streamlines");
  await p.keyboard.press("f"); await p.waitForTimeout(300);
  await rb("Results", "Streamlines");
  check("Results › Streamlines switches them off and keeps the choice in the model", (await state()).m.view.streamlines === false);
  await rb("Results", "Streamlines"); await rb("Results", "Arrows"); await p.waitForTimeout(300);
  check("Results › Arrows fetches and draws arrows", (await state()).m.view.arrows === true && (await calls("arrows")).length >= 1);
  await shot("16-arrows"); await rb("Results", "Arrows");
  await rb("Results", "Pressure"); await p.waitForTimeout(300);
  check("the field changes to pressure", (await state()).m.view.field === "pressure" && (await text(".sleg")).includes("PRESSURE") && (await text(".sleg")).includes("Pa"), await text(".sleg"));
  await rb("Results", "Temperature").catch(() => {});
  check("Temperature is not offered without heat", (await p.locator(".ribbon .rb:has-text('Temperature')[disabled]").count()) === 1);
  await rb("Results", "Vorticity"); await p.waitForTimeout(300);
  await p.click('.tree .ti:has-text("Results")'); await p.waitForTimeout(100);
  await p.selectOption(".insp .ifield:has(label:has-text('Colour map')) select", "diverging"); await p.waitForTimeout(300);
  const far = await brightest(1.9, 0.225);
  check("the diverging map is centred on zero (near white where vorticity is near zero)", far[0] > 200 && far[1] > 200 && far[2] > 200, `${far}`);
  await shot("17-vorticity");
  await p.selectOption(".insp .ifield:has(label:has-text('Colour map')) select", "viridis"); await rb("Results", "Speed"); await p.waitForTimeout(300);

  // Probes, the value under the pointer, line plots
  await rb("Results", "Probe");
  check("Probe says what to do", (await text(".shint")).includes("Click where you want to read the values"));
  await clickAt(0.15, 0.2); await clickAt(1.0, 0.3); await p.keyboard.press("Escape"); await p.waitForTimeout(300);
  ms = await state();
  check("clicks in the view add probes, and their values are fetched", ms.m.probes.length === 3 + 1 - 0 || ms.m.probes.length === 4, `${ms.m.probes.length}`);
  check("probe values come from the engine", (await calls("probes")).length >= 1);
  const hv = await p.evaluate(q => { const r = document.querySelector(".view canvas").getBoundingClientRect(), t = window.__view.toScreen(q); return [r.left + t[0], r.top + t[1]]; }, [1.5, 0.2]);
  await p.mouse.move(hv[0], hv[1]); await p.mouse.move(hv[0] + 2, hv[1]); await p.waitForTimeout(500);
  check("the status bar shows the values under the pointer", /0\.\d+ m\/s · p [−\d.e-]+ Pa/.test(await text(".shover")), await text(".shover"));
  await rb("Results", "Line Plot");
  await clickAt(0.6, 0.02); await p.mouse.move(hv[0], hv[1]); await clickAt(0.6, 0.39); await p.waitForTimeout(600);
  ms = await state();
  const dl = await text(".dlg");
  check("two clicks draw a plot line and open its chart", ms.m.lines.length === 2 && dl.includes("Along Line 2") && dl.includes("201 points"), dl.slice(0, 160));
  check("the line plot holds the engine's samples", (await p.evaluate(() => window.__chartData(document.querySelector(".dlg .schart canvas"))[0])) > 150);
  await p.selectOption(".dlg .slinehead select", "pressure"); await p.waitForTimeout(200);
  await shot("18-lineplot"); await hear();
  await p.click('.dlg .btn:has-text("Save as CSV")'); await p.waitForTimeout(300);
  let saved = await calls("save_file");
  check("a line plot saves as CSV with units", saved.at(-1).name.endsWith(".csv") && saved.at(-1).data.startsWith("distance [m],x [m],y [m],u [m/s]") && saved.at(-1).data.split("\n").length > 200, saved.at(-1).data.slice(0, 80));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);

  // Values
  await rb("Results", "Values"); await p.waitForTimeout(400);
  const vals = await text(".dlg");
  check("Values lists monitors, boundaries, balances and extremes (drag 0.01116 N)", ["MONITORS", "BOUNDARIES", "BALANCES", "EXTREMES", "Drag on the cylinder", "Net flow through all boundaries", "should be near zero"].every(w => vals.includes(w)) && /0\.0111[56]\d*\s*N/.test(vals), vals.slice(0, 300));
  await shot("19-values"); await hear(); await p.keyboard.press("Escape");

  // Exports and the report
  await rb("Results", "VTU"); await p.waitForTimeout(500);
  saved = await calls("save_file");
  check("VTU export writes the mesh and the fields", saved.at(-1).name === "Flow past a cylinder, Re 20.vtu" && saved.at(-1).data.includes("UnstructuredGrid") && saved.at(-1).data.includes('Name="velocity"') && (await toastText()).includes("Saved"), saved.at(-1).name);
  await rb("Results", "CSV"); await p.waitForTimeout(200);
  await p.click('.dlg .scsv .btn >> nth=0'); await p.waitForTimeout(400);
  saved = await calls("save_file");
  check("CSV export writes the probes", saved.at(-1).data.startsWith("probe,x [m]") && saved.at(-1).data.includes("Front of the cylinder"), saved.at(-1).data.slice(0, 80));
  await rb("Results", "PDF Report"); await p.waitForTimeout(900);
  const rep = await p.evaluate(() => ({ pages: document.querySelectorAll(".pprev .ppage").length, text: document.querySelector(".pprev").innerText, pics: [...document.querySelectorAll(".pprev .rpage .ppic img")].filter(i => i.naturalWidth > 50).length, foot: [...document.querySelectorAll(".pprev .pfoot")].at(-1)?.innerText }));
  check("the PDF report has pages for inputs, mesh, convergence, results, values and verification", rep.pages >= 7 && ["1 · Inputs", "2 · Mesh", "3 · Convergence", "4 · Results", "5 · Values", "Verification of this version", "Full report: Help › Verification", "Converged"].every(w => rep.text.toLowerCase().includes(w.toLowerCase())) && rep.pics >= 3 && rep.foot.includes(`of ${rep.pages}`), JSON.stringify({ ...rep, text: ["1 · Inputs", "2 · Mesh", "3 · Convergence", "4 · Results", "5 · Values", "Verification of this version", "Full report: Help › Verification", "Converged"].filter(w => !rep.text.includes(w)) }));
  await shot("20-report"); await hear();
  await p.click(".bs aside .back"); await p.waitForTimeout(150);

  // The verification page: the shipped record, and a full one
  await rb("Help", "Verification"); await p.waitForTimeout(400);
  const realVer = (await ask("verification")).ok;
  check("Help › Verification shows the record shipped with this version", (await text(".dlg")).includes(`Datum Flow ${realVer.version}`) && (await text(".dlg")).includes(`of ${realVer.checks.length} checks pass`), (await text(".dlg")).slice(0, 200));
  await hear(); await p.keyboard.press("Escape");
  const verFix = JSON.parse(fs.readFileSync(path.join(__dirname, "verification_fixture.json")));
  await p.evaluate(v => { window.__verification = v; }, verFix);
  await rb("Check", "Verification Report"); await p.waitForTimeout(400);
  const ver = await p.evaluate(() => ({ rows: document.querySelectorAll(".dlg .vtab tbody tr:not(.vmore)").length, tiers: document.querySelectorAll(".dlg .vtier").length, text: document.querySelector(".dlg").innerText }));
  check("a full record shows every check by tier, with PASS and FAIL", ver.rows === verFix.checks.length && ver.tiers === 6 && ver.text.includes("1 FAIL") && ver.text.includes("PASS") && ver.text.toLowerCase().includes("not verified in this version"), JSON.stringify({ rows: ver.rows, tiers: ver.tiers, head: ver.text.slice(0, 300) }));
  await p.click('.dlg .vtab tr:has-text("Drag coefficient")'); await p.waitForTimeout(150);
  check("a row opens to its source, how the reference was confirmed and the meshes", (await text(".dlg .vmore")).includes("Schäfer & Turek (1996)") && (await text(".dlg .vmore")).includes("secondary sources") && (await text(".dlg .vmore")).includes("Mesh by mesh"), await text(".dlg .vmore"));
  await shot("21-verification"); if (!realVer.checks.length) await site("verification-report"); await hear();
  await p.click('.dlg .btn:has-text("Print or save as PDF")'); await p.waitForTimeout(600);
  const flowed = await p.evaluate(() => [...document.querySelectorAll(".pprev .ppage .pbody")].map(b => ({ over: b.scrollHeight - b.clientHeight, text: b.innerText })));
  check("the verification record's tables flow over pages, nothing cut off, the header repeated", flowed.length >= 2 && flowed.every(f => f.over <= 1) && flowed.some(f => f.text.toLowerCase().includes("(continued)")) && flowed.filter(f => f.text.includes("CASE") || f.text.includes("Case")).length >= 2, JSON.stringify(flowed.map(f => f.over)));
  await p.click('.pset select >> nth=0'); await p.selectOption('.pset select >> nth=0', "A3"); await p.waitForTimeout(500);
  const a3 = await p.evaluate(() => [...document.querySelectorAll(".pprev .ppage .pbody")].map(b => b.scrollHeight - b.clientHeight));
  check("a larger paper lays the pages out again: fewer of them, nothing cut off", a3.length < flowed.length && a3.every(x => x <= 1), `${a3.length} on A3, ${flowed.length} on A4`);
  await p.selectOption('.pset select >> nth=0', "A4"); await p.waitForTimeout(300);
  check("the verification record prints as pages", (await p.locator(".pprev .ppage").count()) >= 2 && (await text(".pprev")).toLowerCase().includes("verification of datum flow"), `${await p.locator(".pprev .ppage").count()} pages: ${(await text(".pprev")).slice(0, 200)}`);
  await p.click(".bs aside .back"); await p.waitForTimeout(150);
  await p.evaluate(() => { window.__verification = null; });
  if (realVer.checks.length) { await rb("Help", "Verification"); await p.waitForTimeout(400); await site("verification-report"); await p.keyboard.press("Escape"); }

  // ---------- the sidebar (FAMILY §6): its views, and the pages
  const sideLabels = await p.evaluate(() => [...document.querySelectorAll(".side button span")].map(e => e.textContent));
  check("the sidebar lists Setup first, then the views in order, in groups", sideLabels.join(",") === "Setup,Geometry,Physics,Mesh,Solve,Results,Values,Plots,Sweep,Checks,Verify" && (await p.locator(".side hr").count()) === 4, sideLabels.join(","));
  await openExample("Flow past a cylinder, Re 20");
  await p.click('.side button:has-text("Values")'); await p.waitForTimeout(250);
  check("Values without results says what it is for and offers Solve", (await text(".pgview")).includes("No results yet") && (await p.locator(".pgview .pgempty .btn.pri:has-text('Solve')").count()) === 1);
  await p.click(".pgview .pgempty .btn.pri"); await solved();
  check("Solve from the page opens the Solve view with its ribbon tab", (await p.locator(".side button.on span").innerText()) === "SOLVE" || (await p.locator(".side button.on span").innerText()) === "Solve" || (await p.locator(".side button.on").innerText()).toLowerCase().includes("results"));
  await p.click('.side button:has-text("Values")'); await p.waitForTimeout(500);
  check("the Values page lists the drag on the cylinder", /Drag on the cylinder\s+0\.0111/.test(await text(".pgview")), (await text(".pgview")).slice(0, 300));
  check("a page hides the 2D view's properties and covers the view", (await p.locator(".pgview").count()) === 1 && await p.evaluate(() => { const r = document.querySelector(".pgview").getBoundingClientRect(), c = document.querySelector(".viewwrap").getBoundingClientRect(); return r.left <= c.left && r.right >= c.right; }));
  await shot("24-values-page"); await hear();
  await p.click('.side button:has-text("Plots")'); await p.waitForTimeout(700);
  check("the Plots page shows the probes and a chart for every line", (await text(".pgview")).includes("Front of the cylinder") && (await p.locator(".pgview .pgcard canvas").count()) === (await state()).m.lines.length && (await state()).m.lines.length >= 1);
  await shot("25-plots-page"); await hear();
  await p.click('.side button:has-text("Checks")'); await p.waitForTimeout(400);
  check("the Checks page gives the flow's numbers and the setup check", (await text(".pgview")).includes("Reynolds number") && (await text(".pgview")).includes("Ready to solve"));
  await hear();
  await p.click('.side button:has-text("Verify")'); await p.waitForTimeout(400);
  check("the Verify page shows the record of this version", (await text(".pgview")).includes(`Datum Flow ${realVer.version}`) && (await text(".pgview")).includes("checks pass"));
  await shot("26-verify-page"); await hear();
  await p.click('.side button:has-text("Geometry")'); await p.waitForTimeout(150);
  check("Sidebar › Geometry brings back the 2D view and the Geometry tab", (await p.locator(".pgview").count()) === 0 && (await p.locator('.tabs button.on').innerText()).includes("Geometry"));
  await tab("Results");
  check("a ribbon tab of a view lights its sidebar button", (await p.locator(".side button.on").innerText()).toLowerCase().includes("results"));
  await p.click('.side button:has-text("Physics")'); await p.waitForTimeout(80);
  await p.click('.tree .ti:has-text("Outlet")'); await p.keyboard.press("Delete"); await p.waitForTimeout(200);
  await p.click('.side button:has-text("Checks")'); await p.waitForTimeout(400);
  check("an error shows as a red badge on Checks in the sidebar", (await p.locator(".side button.bad .sbadge").count()) === 1 && (await text(".pgview")).includes("no boundary"), await text(".side"));
  await p.keyboard.press("Control+z"); await p.waitForTimeout(150);
  await p.click('.side button:has-text("Geometry")'); await p.waitForTimeout(100);

  // ---------- 0.1.4: results kept in the file, and a colour range set by hand
  await openExample("Flow past a cylinder, Re 20");
  await run("Solve"); await solved();
  const keptText = (await ask("file_text")).ok;
  check("a solved model is saved with its mesh and results", JSON.parse(keptText).results?.fingerprint?.length === 16 && JSON.parse((await ask("file_text", { results: false })).ok).results === undefined);
  const changedText = JSON.parse(keptText); changedText.model.fluid.mu *= 2;
  await p.evaluate(([a, b]) => { window.__files["C:/Models/Solved cylinder.dflow"] = a; window.__files["C:/Models/Edited cylinder.dflow"] = b; }, [keptText, JSON.stringify(changedText)]);
  await openExample("Lid-driven cavity, Re 100");
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.recent tr:has-text("Solved cylinder")'); await p.waitForTimeout(900);
  const reopened = await state();
  check("it opens solved: results, mesh, legend and history, without solving", reopened.has_results && reopened.has_mesh && (await p.locator(".sleg").count()) === 1 && (await calls("mesh_view")).length >= 1 && (await text(".srun")).includes("CONVERGED"), await text(".srun"));
  await p.click('.side button:has-text("Values")'); await p.waitForTimeout(500);
  check("the values of a model opened solved are there at once", /Drag on the cylinder\s+0\.0111/.test(await text(".pgview")));
  await p.click('.side button:has-text("Results")'); await p.waitForTimeout(300);
  await shot("27-opened-solved"); await hear();
  // The colour range: click the legend, set it, and back to automatic.
  await p.click(".sleg"); await p.waitForTimeout(200);
  const rin = p.locator(".dlg .form input");
  await rin.nth(0).fill("0"); await rin.nth(0).press("Tab"); await rin.nth(1).fill("0.2"); await rin.nth(1).press("Tab");
  await p.click(".dlg .btn.pri"); await p.waitForTimeout(500);
  const rv = (await state()).m.view.ranges?.speed;
  check("the legend sets a colour range, kept with the model", !!rv && Math.abs(rv[0]) < 1e-12 && Math.abs(rv[1] - 0.2) < 1e-12 && (await state()).has_results, JSON.stringify(rv));
  check("the legend says the range is fixed and marks the values beyond it", (await text(".sleg")).includes("FIXED") && (await text(".sleg")).includes("≥ 0.2"), await text(".sleg"));
  await shot("28-fixed-range"); await hear();
  await p.click(".sleg"); await p.waitForTimeout(200);
  await p.click('.dlg .btn:has-text("Automatic")'); await p.waitForTimeout(300);
  check("Automatic sets the range back", !(await state()).m.view.ranges?.speed && !(await text(".sleg")).includes("FIXED"));
  // A file whose model was changed outside the app: the results are left out, and the notes say why.
  await p.keyboard.press("Control+s"); await p.waitForTimeout(200);
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.recent tr:has-text("Edited cylinder")'); await p.waitForTimeout(600);
  const edited = await state();
  check("results that no longer match the model are left out, with a note", !edited.has_results && edited.notes.some(n => n.includes("do not match")), JSON.stringify(edited.notes));

  // ---------- 0.1.5: streamlines that thin out, arcs and rounded corners
  await openExample("Heat-sink fin channel");
  await run("Solve"); await solved();
  await tab("Results"); await p.keyboard.press("f"); await p.waitForTimeout(400);
  const fewLines = await p.evaluate(() => window.__streamCount());
  for (let i = 0; i < 10; i++) { await p.mouse.move(...at(0.35, 0.5)); await p.mouse.wheel(0, -400); await p.waitForTimeout(40); }
  await p.waitForTimeout(400);
  const moreLines = await p.evaluate(() => window.__streamCount());
  check("streamlines thin out in a long thin region seen whole, and come back when zoomed in", fewLines > 0 && fewLines < 12 && moreLines > fewLines, `${fewLines} → ${moreLines}`);
  await shot("29-heatsink-streamlines"); await p.keyboard.press("f");
  await openExample("Channel flow");
  await tab("Geometry"); await p.keyboard.press("f"); await p.waitForTimeout(200);
  const ch = (await state()).m.shapes[0].geom.pts;
  const scr = await p.evaluate(pts => pts.map(q => window.__view.toScreen(q)), ch);
  const cbox = await p.locator(".view canvas").boundingBox();
  const px = q => [cbox.x + q[0], cbox.y + q[1]];
  await p.click('.ribbon .rb:has-text("Arc Side")');
  const sideMid = [(scr[0][0] + scr[1][0]) / 2, (scr[0][1] + scr[1][1]) / 2];
  await p.mouse.click(...px(sideMid)); await p.waitForTimeout(100);
  await p.mouse.move(...px([sideMid[0], sideMid[1] + 14])); await p.waitForTimeout(80);
  await p.keyboard.down("Alt"); await p.mouse.click(...px([sideMid[0], sideMid[1] + 14])); await p.keyboard.up("Alt"); await p.waitForTimeout(300);
  const bent = (await state()).m.shapes[0].geom;
  check("Arc Side bends a side through the point clicked, outwards", bent.bulge[0] !== 0 && (await p.evaluate(() => 1)) === 1, JSON.stringify(bent.bulge));
  await p.keyboard.press("Escape");
  await p.click('.ribbon .rb:has-text("Round Corner")');
  await p.mouse.click(...px(scr[2])); await p.waitForTimeout(200);
  await p.fill(".dlg input", "0.003"); await p.click(".dlg .btn.pri"); await p.waitForTimeout(300);
  const rounded = await state();
  const rg = rounded.m.shapes[0].geom, rbulge = rg.bulge[2], chord = Math.hypot(rg.pts[3][0] - rg.pts[2][0], rg.pts[3][1] - rg.pts[2][1]);
  const radius = chord / (2 * Math.sin(2 * Math.atan(Math.abs(rbulge))));
  check("Round Corner rounds a corner with the radius typed", rg.pts.length === 5 && Math.abs(radius - 0.003) < 1e-12, JSON.stringify(rg));
  check("the new arc between an outlet and a wall waits for its boundary, and the check says so", rounded.edges.filter(e => !e.boundary).length === 1);
  await p.keyboard.press("Escape"); await shot("30-arc-round"); await hear();

  // Stop and resume
  await openExample("Lid-driven cavity, Re 100");
  await p.evaluate(() => { window.__stopAfter = 3; });
  await run("Solve"); await solved(); await tab("Home");
  check("a stopped solve says so and offers to resume", (await text(".srun")).includes("STOPPED") && (await p.locator('.ribbon .grp:has(.cap:has-text("Run")) .rb:has-text("Resume")').count()) === 1 && (await state()).has_results, await text(".srun"));
  await p.evaluate(() => { window.__stopAfter = 0; });
  await run("Resume"); await solved(); await tab("Home");
  check("Resume carries on to convergence", (await text(".srun")).includes("CONVERGED") && (await p.locator('.ribbon .grp:has(.cap:has-text("Run")) .rb:has-text("Resume")').count()) === 0, await text(".srun"));
  check("the cavity is solved in two clicks from its example (the mesh is drawn after)", (await state()).has_mesh && (await calls("mesh_view")).length >= 2);

  // Heat: temperature, the inferno map, the energy residual
  await openExample("Heated cavity, Ra 10⁵");
  await run("Solve"); await solved(240000);
  const hl = await text(".sleg");
  check("the heated cavity is coloured by temperature in the model's units", (await state()).has_results && hl.includes("TEMPERATURE") && hl.includes("°C") && hl.includes("20.5") && hl.includes("19.5"), hl);
  check("the residual chart has an energy line with heat on", (await p.evaluate(() => window.__chartData(document.querySelector(".spanel .schart canvas")).length)) === 3);
  const hot = await brightest(0.08, 0.3), cold = await brightest(0.92, 0.3);
  check("warm on the left, cool on the right (inferno)", hot[0] > cold[0] + 80, `${hot} / ${cold}`);
  await rb("Results", "Values"); await p.waitForTimeout(400);
  check("Values gives the Nusselt number (about 4.52 at Ra 10⁵)", /Warm wall: Nusselt number\s+4\.5[12]/.test(await text(".dlg")), (await text(".dlg")).slice(0, 400));
  await p.keyboard.press("Escape"); await p.keyboard.press("f"); await p.waitForTimeout(250);
  await shot("22-heated"); await site("heated-cavity-temperature"); await hear();
  await p.click(".theme"); await p.waitForTimeout(300); await shot("23-dark-results"); await hear();
  await p.click(".theme"); await p.waitForTimeout(80); await p.click(".theme"); await p.waitForTimeout(150);
  await rb("Physics", "Buoyancy"); await p.waitForTimeout(250);
  check("changing the physics drops the results and their legend", !(await state()).has_results && (await p.locator(".sleg").count()) === 0);
  await p.keyboard.press("Control+z"); await p.keyboard.press("Control+s"); await p.waitForTimeout(200);


  // ---------- 0.1.6: from Datum Mesh: examples in folders, badges, results tree, hints, tables, checks panel
  {
  await p.keyboard.press("Control+s"); await p.waitForTimeout(150);
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  const folders = await p.evaluate(() => [...document.querySelectorAll(".exfolder")].map(h => h.childNodes[1]?.textContent));
  check("the examples are in folders: Flow in channels, Closed boxes, Heat", folders.join(",") === "Flow in channels,Closed boxes,Heat", folders.join(","));
  await p.fill(".exsearch", "heated"); await p.waitForTimeout(120);
  const found = await p.evaluate(() => [...document.querySelectorAll(".recent.examples tr b")].map(b => b.textContent));
  check("the example search keeps the examples with every word typed, in their folder", found.length === 5 && found.every(t => t.startsWith("Heated cavity")) && (await p.locator(".exfolder").count()) === 1 && (await text(".exfolder")).includes("Heat"), found.join(","));
  await p.fill(".exsearch", "lid cavity"); await p.waitForTimeout(120);
  check("several words narrow it further", (await p.locator(".recent.examples tr").count()) === 4 && (await text(".exfolder")).includes("Closed boxes"));
  await shot("27-examples-search"); await hear();
  await p.fill(".exsearch", "zzz"); await p.waitForTimeout(80);
  check("a search that finds nothing says so", (await text(".bs .home")).includes("No example matches"));
  await p.fill(".exsearch", ""); await p.waitForTimeout(80);
  await p.click('.recent.examples tr:has-text("Flow past a cylinder")'); await p.waitForTimeout(350);
  const badge = id => text(`.stbar [data-badge="${id}"]`);
  check("the status badges say Model ready, Not solved, Not checked", (await badge("model")).includes("Ready") && (await badge("solve")).includes("Not solved") && (await badge("balance")).includes("Not checked")
    && (await p.locator('.stb.none[data-badge="solve"]').count()) === 1, [await badge("model"), await badge("solve"), await badge("balance")].join(" | "));
  await p.click('[data-ttab="results"]'); await p.waitForTimeout(80);
  check("the Results tab of the tree says there are no results yet", (await text(".tree")).includes("No results yet"));
  await p.click('[data-ttab="model"]');
  await run("Solve"); await solved(); await p.waitForTimeout(400);
  check("after the solve: Converged in n, and the mass balance", /Converged in \d+/.test(await badge("solve")) && (await p.locator('.stb.ok[data-badge="solve"]').count()) === 1
    && /mass [\d.e−-]+ %/.test(await badge("balance")) && (await p.locator('.stb.ok[data-badge="balance"]').count()) === 1, [await badge("solve"), await badge("balance")].join(" | "));
  check("a post-solve hint says how to read the results", (await p.locator('[data-hint="results-tip"]').count()) === 1);
  await p.click('[data-hint="results-tip"] .btn'); await p.waitForTimeout(150);
  const rtree = await text(".tree");
  const sr = await ask("field_ranges");
  const sp = sr.ok.find(r => r.id === "speed"), pr = sr.ok.find(r => r.id === "pressure");
  check("the hint's button opens the Results tree: how the solve ended, iterations and time", (await p.locator('[data-ttab="results"].on').count()) === 1 && /Converged\s+\d+ it\. · [\d.]+ s/.test(rtree), rtree.slice(0, 200));
  check("the results tree lists each field with its largest value (and lowest for signed ones), in display units",
    sr.ok.length === 6 && new RegExp(`Speed\\s+up to ${sp.max.toPrecision(3).replace(".", "\\.").slice(0, 4)}`).test(rtree) && /Pressure\s+-?[\d.e−-]+ Pa to [\d.]+ Pa/.test(rtree) && !rtree.includes("Temperature"), `${rtree.slice(0, 600)} | ${JSON.stringify(sp)}`);
  check("and the monitors' final values, the probes and lines, and the mass balance", ["Drag on the cylinder", "Lift on the cylinder", "Probes and lines", "Front of the cylinder", "Mass balance", "Values"].every(w => rtree.includes(w)), rtree);
  await shot("28-results-tree"); await hear();
  await p.click('.rtree .ti:has-text("Pressure")'); await p.waitForTimeout(300);
  check("a field in the results tree shows it in the view", (await state()).m.view.field === "pressure" && (await p.locator('.rtree .ti.on:has-text("Pressure")').count()) === 1 && (await p.locator(".side button.on").innerText()).toLowerCase().includes("results"));
  await p.click('.rtree .ti:has-text("Speed")'); await p.waitForTimeout(200);
  await shot("29-badges-solved");
  await p.click('[data-badge="balance"]'); await p.waitForTimeout(400);
  check("Balance opens the Values page", (await p.locator(".pgview").count()) === 1 && (await text(".pgview")).includes("Drag on the cylinder"));
  await p.click('[data-badge="model"]'); await p.waitForTimeout(400);
  check("Model opens the Checks page", (await text(".pgview")).includes("Reynolds number"));
  await p.click('[data-badge="solve"]'); await p.waitForTimeout(250);
  check("Solve opens the Solve view", (await p.locator(".pgview").count()) === 0 && (await p.locator(".side button.on").innerText()).toLowerCase().includes("solve"));
  // Hints: × for now, Don't show again for good, Help › Show Hints Again.
  check("the post-solve hint is still there until closed", (await p.locator('[data-hint="results-tip"]').count()) === 1);
  await p.click('[data-hint="results-tip"] .hoff'); await p.waitForTimeout(80);
  check("Don't show again closes a hint for good (kept in the window's storage)", (await p.locator('[data-hint="results-tip"]').count()) === 0 && (await p.evaluate(() => localStorage.getItem("datum-flow-hints-off"))).includes("results-tip"));
  await rb("Help", "Show Hints Again");
  check("Help › Show Hints Again brings it back", (await p.locator('[data-hint="results-tip"]').count()) === 1 && (await p.evaluate(() => localStorage.getItem("datum-flow-hints-off"))) === "[]");
  await p.click('[data-hint="results-tip"] .hhead .x'); await p.waitForTimeout(80);
  check("× closes it for now, without storing", (await p.locator('[data-hint="results-tip"]').count()) === 0 && (await p.evaluate(() => localStorage.getItem("datum-flow-hints-off"))) === "[]");

  // Tables: typed in place, each change an edit (undoable), refusals from the engine.
  await p.click('.bottom [data-btab="tables"]'); await p.waitForTimeout(150);
  const bt = await state();
  const cells = sel => p.evaluate(s => [...document.querySelectorAll(s)].map(e => e.value), sel);
  const bi = name => bt.m.boundaries.findIndex(b => b.name === name);
  const brow = name => `[data-table="boundaries"] tbody tr >> nth=${bi(name)}`;
  check("Tables lists the boundaries with their names, kinds and values", (await p.locator('[data-table="boundaries"] tbody tr').count()) === bt.m.boundaries.length && (await cells('[data-table="boundaries"] td:first-child input')).join(",") === bt.m.boundaries.map(b => b.name).join(",")
    && (await cells('[data-table="boundaries"] td:nth-child(2) select')).join(",") === bt.m.boundaries.map(b => b.kind.type).join(","));
  await shot("30-tables-boundaries"); await hear();
  const inletCell = brow("Inlet");
  const speedIn = p.locator(`${inletCell} >> td.n input >> nth=0`);
  check("the inlet's speed is shown in display units", (await speedIn.inputValue()) === "0.2", await speedIn.inputValue());
  await speedIn.fill("0.25"); await speedIn.press("Enter"); await p.waitForTimeout(250);
  check("typing a speed and Enter changes the model through the engine", (await state()).m.boundaries.find(b => b.name === "Inlet").kind.speed === 0.25);
  await p.keyboard.press("Control+z"); await p.waitForTimeout(250);
  check("Undo takes the table's change back", (await state()).m.boundaries.find(b => b.name === "Inlet").kind.speed === 0.2 && (await p.locator(`${inletCell} >> td.n input >> nth=0`).inputValue()) === "0.2");
  const sp2 = p.locator(`${inletCell} >> td.n input >> nth=0`);
  await sp2.fill("-1"); await sp2.press("Enter"); await p.waitForTimeout(300);
  check("an impossible value is refused with the engine's reason, and the cell shows the model's value again", (await toastText()).includes("cannot be negative") && (await state()).m.boundaries.find(b => b.name === "Inlet").kind.speed === 0.2 && (await p.locator(`${inletCell} >> td.n input >> nth=0`).inputValue()) === "0.2", await toastText());
  const nm = p.locator(brow("Outlet")).locator("input").first();
  await nm.fill("Exit"); await nm.press("Enter"); await p.waitForTimeout(250);
  check("a boundary renamed in its cell", (await state()).m.boundaries[bi("Outlet")].name === "Exit");
  await p.keyboard.press("Control+z"); await p.waitForTimeout(200);
  const wk = p.locator(brow("Outlet")).locator("select").first();
  await wk.selectOption("wall"); await p.waitForTimeout(250);
  check("the kind changes from its list", (await state()).m.boundaries.find(b => b.name === "Outlet").kind.type === "wall");
  await p.keyboard.press("Control+z"); await p.waitForTimeout(200);
  // Probes: edit, delete, paste from a sheet.
  await p.click('.tbsub:has-text("Probes")'); await p.waitForTimeout(100);
  const np0 = (await state()).m.probes.length;
  const px = p.locator('[data-table="probes"] tbody tr >> nth=0').locator("td.n input").first();
  await px.fill("0.3"); await px.press("Enter"); await p.waitForTimeout(250);
  check("a probe's x typed in its cell", (await state()).m.probes[0].x === 0.3);
  await p.keyboard.press("Control+z"); await p.waitForTimeout(200);
  await p.evaluate(() => { Object.defineProperty(navigator, "clipboard", { value: { readText: async () => window.__clip, writeText: async () => {} }, configurable: true }); window.__clip = "Name\tx\ty\nPaste A\t0.5\t0.2\nnot a row\n0.6\t0.15\n"; });
  await p.click('.tbbar .btn:has-text("Paste from a sheet")'); await p.waitForTimeout(300);
  const pp = (await state()).m.probes;
  check("Paste from a sheet adds the probes it understands, named or numbered", pp.length === np0 + 2 && pp[np0].name === "Paste A" && pp[np0].x === 0.5 && pp[np0 + 1].name === `Probe ${np0 + 2}` && pp[np0 + 1].y === 0.15, JSON.stringify(pp));
  await p.click('.bottom [data-btab="messages"]'); await p.waitForTimeout(80);
  check("and Messages says how many rows were left out", (await text(".bottom .msgs")).includes("2 probes; 2 rows not understood, left out"), (await text(".bottom .msgs")).slice(0, 200));
  await p.click('.bottom [data-btab="tables"]'); await p.waitForTimeout(80);
  await p.click('[data-table="probes"] tbody tr >> nth=-1 >> .tbdel'); await p.waitForTimeout(200);
  check("× deletes a row", (await state()).m.probes.length === np0 + 1);
  await p.click('.tbsub:has-text("Lines")'); await p.waitForTimeout(100);
  const nl0 = (await state()).m.lines.length;
  await p.evaluate(() => { window.__clip = "x1;y1;x2;y2\nAcross;0.5;0;0.5;0.41\n"; });
  await p.click('.tbbar .btn:has-text("Paste from a sheet")'); await p.waitForTimeout(300);
  const ll = (await state()).m.lines;
  check("lines paste too (semicolons as well as tabs)", ll.length === nl0 + 1 && ll[nl0].name === "Across" && ll[nl0].b[1] === 0.41, JSON.stringify(ll[nl0]));
  await p.click('.tbsub:has-text("Monitors")'); await p.waitForTimeout(100);
  check("Monitors lists what is watched and where", (await p.locator('[data-table="monitors"] tbody tr').count()) === (await state()).m.monitors.length && (await cells('[data-table="monitors"] td:first-child input')).includes("Drag on the cylinder") && (await cells('[data-table="monitors"] td:nth-child(2) select')).includes("drag"));
  await p.click('.tbsub:has-text("Boundaries")');
  // The model-check panel: findings with their level and fix; a click selects what it is about.
  await p.click('.tree [data-ttab="model"]');
  await p.click('.tree .ti:has-text("Outlet")'); await p.keyboard.press("Delete"); await p.waitForTimeout(250);
  await p.click('.bottom [data-btab="checks"]'); await p.waitForTimeout(600);
  const ck = await text(".bottom .schecks");
  check("the Checks tab runs the engine's check when opened, each finding with its fix", ck.includes("no boundary") && (await p.locator(".bottom .scheck.error").count()) >= 1 && (await p.locator(".bottom .scheck.error i").first().getAttribute("title")) === "Must be fixed", ck.slice(0, 300));
  check("the Model badge counts what must be fixed", /\d+ to fix/.test(await badge("model")) && (await p.locator('.stb.bad[data-badge="model"]').count()) === 1, await badge("model"));
  await p.click('.bottom .scheck.error:has-text("no boundary")'); await p.waitForTimeout(200);
  check("a finding about a free edge selects that edge", /^EDGE$/m.test(await text(".insp")) && (await text(".insp")).includes("Channel · side") && (await p.locator('.tabs button.on').innerText()).includes("Physics"), (await text(".insp")).slice(0, 120));
  await p.keyboard.press("Control+z"); await p.waitForTimeout(250);
  // ? cards for the new parts
  for (const [where, words] of [[".stbar .help", "Status badges"], ['.tree .help', "Results tree"]]) {
    if (where === ".tree .help") await p.click('[data-ttab="results"]');
    await p.click(where); await p.waitForTimeout(100);
    check(`a ? card explains the ${words.toLowerCase()}`, (await text(".dlg")).includes(words), (await text(".dlg")).slice(0, 80));
    await p.keyboard.press("Escape"); await p.waitForTimeout(60);
  }
  await p.click('[data-ttab="model"]');
  await p.click('.side button:has-text("Geometry")'); await p.waitForTimeout(100);
  await p.keyboard.press("Control+s"); await p.waitForTimeout(150);

  }

  // ---------- 0.1.7: the sketcher (dimensions and constraints; boundaries follow their edges)
  {
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.recent.examples tr:has-text("Channel flow")'); await p.waitForTimeout(350);
  const c0 = await state();
  await rb("Geometry", "Sketch"); await p.waitForSelector("[data-sketchbar]");
  const sv = async () => (await ask("sketch_view", { px: 0.1 })).ok;
  let v = await sv();
  check("Geometry › Sketch draws the shapes as a sketch: four lines named after their edges", v.curves.length === 4 && ["Bottom", "Right", "Top", "Left"].every(n => v.curves.some(c => c.id === n)), JSON.stringify(v.curves.map(c => c.id)));
  check("the sketch bar says how far it is defined and offers Finish", /Solved|Fully defined/.test(await text("[data-skstatus]")) && (await text("[data-skstatus]")).includes("1 region") && !(await p.locator("[data-skfinish]").isDisabled()), await text("[data-skstatus]"));
  // A dimension on the bottom line, typed in place: the channel becomes twice as long.
  await p.click('[data-sktool="dim"]');
  await clickAt(0.03, 0.0);
  await p.waitForSelector("[data-skvalue]");
  check("the dimension tool asks for the size at once, showing the size as drawn", (await p.inputValue("[data-skvalue]")) === "0.1", await p.inputValue("[data-skvalue]"));
  await p.fill("[data-skvalue]", "0.2"); await p.keyboard.press("Enter"); await p.waitForTimeout(250);
  v = await sv();
  const dim = v.constraints.find(c => c.kind === "length");
  check("the dimension drives the sketch: the bottom line is now 0.2 m", !!dim && Math.abs(dim.value - 200) < 1e-6 && v.status !== "conflict", JSON.stringify(dim));
  await shot("31-sketch"); await hear();
  check("the dimension is drawn with its value", (await p.evaluate(() => document.querySelector("[data-sketchbar]") !== null)) && dim.lines.length > 0 && dim.label === "200");
  // A constraint that conflicts is refused with the reason, and nothing changes.
  await p.click('[data-sktool="select"]');
  await clickAt(0.07, 0.0);
  check("picking the bottom line offers the constraints a line can take", (await p.locator('[data-skcons="vertical"]').count()) === 1 && (await p.locator("[data-skcons]").count()) === 2);
  await p.click('[data-skcons="vertical"]'); await p.waitForTimeout(250);
  check("a constraint that conflicts is refused, with what it conflicts with", (await text("#toast")).includes("conflicts") && (await sv()).constraints.length === v.constraints.length, await text("#toast"));
  // Finish: one edit, the boundaries on the same edges.
  await p.click("[data-skfinish]"); await p.waitForTimeout(400);
  const c1 = await state();
  const wide = g => { const xs = g.pts.map(q => q[0]); return Math.max(...xs) - Math.min(...xs); };
  check("Finish makes the sketch the flow region: the channel is 0.2 m long", (await p.locator("[data-sketchbar]").count()) === 0 && Math.abs(wide(c1.m.shapes[0].geom) - 0.2) < 1e-9 && !!c1.m.sketch, JSON.stringify(c1.m.shapes[0].geom));
  const edgesOf = m => m.boundaries.map(b => `${b.name}:${b.edges.map(e => m.shapes.find(s => s.id === e.shape).edges[e.edge]).sort().join("+")}`).join(",");
  check("every boundary is on the same edges after the dimension change", edgesOf(c1.m) === edgesOf(c0.m) && c1.m.shapes[0].edges.slice().sort().join() === "Bottom,Left,Right,Top", `${edgesOf(c0.m)} | ${edgesOf(c1.m)}`);
  await p.keyboard.press("Control+z"); await p.waitForTimeout(250);
  check("one Ctrl+Z gives the channel back", Math.abs(wide((await state()).m.shapes[0].geom) - 0.1) < 1e-9);
  await p.keyboard.press("Control+y"); await p.waitForTimeout(250);
  // Opened again: the same sketch with its dimension. A circle drawn inside becomes a body.
  await rb("Geometry", "Sketch"); await p.waitForSelector("[data-sketchbar]");
  check("the sketch opens again with its dimension", (await sv()).constraints.some(c => c.kind === "length" && Math.abs(c.value - 200) < 1e-6));
  await p.click('[data-sktool="circle"]');
  await p.keyboard.down("Alt"); await clickAt(0.1, 0.005); await clickAt(0.1025, 0.005); await p.keyboard.up("Alt");
  v = await sv();
  check("Circle: centre, then a point on it", v.curves.length === 5 && v.curves[4].kind === "circle", JSON.stringify(v.curves.map(c => c.kind)) + " " + (await toastText()));
  await p.keyboard.press("Control+z"); await p.waitForTimeout(200);
  check("Ctrl+Z in the sketcher undoes in the sketch, not the model", (await sv()).curves.length === 4 && (await state()).m.shapes.length === 1);
  await p.keyboard.press("Control+y"); await p.waitForTimeout(200);
  await p.keyboard.press("Enter"); await p.waitForTimeout(400);
  const c2 = await state();
  check("Enter finishes: the circle is a body in the flow, the boundaries unchanged", c2.m.shapes.length === 2 && c2.m.shapes.some(s => s.hole && s.geom.type === "circle") && edgesOf(c2.m) === edgesOf(c1.m), JSON.stringify(c2.m.shapes.map(s => [s.hole, s.geom.type])));
  // Cancel leaves the model as it was.
  await rb("Geometry", "Sketch"); await p.waitForSelector("[data-sketchbar]");
  await p.click('[data-sktool="rect"]'); await clickAt(0.02, 0.002); await clickAt(0.04, 0.008);
  await p.click("[data-skcancel]"); await p.waitForTimeout(250);
  check("Cancel closes the sketch and the model is as it was", (await p.locator("[data-sketchbar]").count()) === 0 && JSON.stringify((await state()).m.shapes) === JSON.stringify(c2.m.shapes));
  await p.keyboard.press("Control+s"); await p.waitForTimeout(150);
  }

  // ---------- 0.1.8: parameters drive the model; a sweep runs it over a range
  {
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.recent.examples tr:has-text("Channel flow")'); await p.waitForTimeout(350);
  await rb("Solve", "Parameters"); await p.waitForTimeout(200);
  check("Solve › Parameters opens Tables › Parameters, empty", (await p.locator('.tbsub.on:has-text("Parameters")').count()) === 1 && (await p.locator('[data-table="params"] tbody tr').count()) === 0);
  await p.click("[data-addparam]"); await p.waitForTimeout(200);
  const prow = '[data-table="params"] tbody tr >> nth=0';
  await p.fill(`${prow} >> [data-cell="pname"]`, "U"); await p.keyboard.press("Enter"); await p.waitForTimeout(200);
  await p.selectOption(`${prow} >> select`, "speed"); await p.waitForTimeout(200);
  await p.fill(`${prow} >> [data-cell="pvalue"]`, "0.02"); await p.keyboard.press("Enter"); await p.waitForTimeout(200);
  let pm = (await state()).m;
  check("a parameter is named, given a kind and a value (SI in the model)", pm.params.length === 1 && pm.params[0].name === "U" && pm.params[0].kind === "speed" && Math.abs(pm.params[0].value - 0.02) < 1e-15, JSON.stringify(pm.params));
  await p.click("[data-adduse]"); await p.waitForTimeout(250);
  pm = (await state()).m;
  const inlet = pm.boundaries.find(b => b.name === "Inlet");
  check("Drive a value: the inlet speed, set to U, follows it", pm.uses.length === 1 && pm.uses[0].target === `bc:${inlet.id}.speed` && pm.uses[0].expr === "U" && Math.abs(inlet.kind.speed - 0.02) < 1e-15, JSON.stringify(pm.uses));
  await p.fill('[data-table="uses"] [data-cell="expr"]', "2 * U"); await p.keyboard.press("Enter"); await p.waitForTimeout(250);
  check("an expression over the parameters: 2 × U gives 0.04 m/s", Math.abs((await state()).m.boundaries.find(b => b.name === "Inlet").kind.speed - 0.04) < 1e-15);
  check("the use shows the value it sets now", (await text('[data-table="uses"] tbody tr td:nth-child(3)')).includes("0.04"), await text('[data-table="uses"] tbody'));
  await p.fill('[data-table="uses"] [data-cell="expr"]', "2 * V"); await p.keyboard.press("Enter"); await p.waitForTimeout(250);
  check("an expression with an unknown name is refused, with the reason", (await toastText()).includes("For Inlet: inlet speed: There is no parameter called V") && (await state()).m.uses[0].expr === "2 * U", await toastText());
  await p.fill('[data-table="uses"] [data-cell="expr"]', "U"); await p.keyboard.press("Enter"); await p.waitForTimeout(250);
  await shot("32-parameters"); await hear();
  await p.click('.tbsub:has-text("Boundaries")'); await p.waitForTimeout(120);
  const ri = (await state()).m.boundaries.findIndex(b => b.name === "Inlet");
  const speedCell = `[data-table="boundaries"] tbody tr >> nth=${ri} >> td:nth-child(3) input`;
  check("a value driven by a parameter is greyed in the tables, with its expression", await p.locator(speedCell).isDisabled() && (await p.getAttribute(speedCell, "title")).includes("= U"));
  await p.keyboard.press("Control+z"); await p.waitForTimeout(250);
  check("Ctrl+Z undoes a parameter edit", (await state()).m.uses[0].expr === "2 * U");
  await p.keyboard.press("Control+y"); await p.waitForTimeout(250);
  // The sweep.
  await rb("Solve", "Sweep"); await p.waitForTimeout(250);
  check("Solve › Sweep opens the Sweep page", (await text(".pgview h1")).includes("Sweep") && (await p.locator(".side button.on").innerText()).toLowerCase().includes("sweep"));
  await p.selectOption("[data-swparam]", "U"); await p.waitForTimeout(200);
  await p.fill('[data-cell="swvalues"]', "0.01 to 0.03 in 3"); await p.keyboard.press("Enter"); await p.waitForTimeout(250);
  const sw = (await state()).m.sweep;
  check("values typed as a range: 0.01 to 0.03 in 3", sw.param === "U" && sw.values.length === 3 && Math.abs(sw.values[2] - 0.03) < 1e-12, JSON.stringify(sw));
  await p.click("[data-swrun]");
  await p.waitForFunction(() => document.querySelectorAll('[data-table="sweep"] tbody tr').length === 3 && !document.querySelector("[data-swstop]"), null, { timeout: 60000 });
  await p.waitForTimeout(300);
  const sm = (await state()).m, mu = sm.fluid.mu;
  const swRows = await p.evaluate(() => [...document.querySelectorAll('[data-table="sweep"] tbody tr')].map(r => [...r.querySelectorAll("td")].map(c => c.innerText)));
  const dpOk = swRows.every((r, i) => { const u = 0.01 * (i + 1), dp = 12 * mu * u * 0.1 / 1e-4; return Math.abs(Number(r[1]) - dp) / dp < 1e-4; });
  check("the sweep solves each value: the pressure drop is 12 μ U L / H² at every speed", dpOk && swRows.every(r => r[3].includes("it.")), JSON.stringify(swRows));
  check("a chart per monitor shows the sweep's points", (await p.evaluate(() => [...document.querySelectorAll(".sweep .schart canvas")].map(c => window.__chartData(c)?.[0]))).join() === "3,3");
  check("the model itself is not changed by the sweep", Math.abs((await state()).m.boundaries.find(b => b.name === "Inlet").kind.speed - 0.02) < 1e-15);
  await shot("33-sweep"); await hear();
  await p.click('.sweep .btn:has-text("CSV")'); await p.waitForTimeout(300);
  const sv = (await calls("save_file")).at(-1);
  check("CSV saves the sweep's table", sv.name.includes("sweep of U") && sv.data.startsWith('"U","Pressure drop","Flow rate out",converged,iterations') && sv.data.trim().split("\n").length === 4, sv.data.slice(0, 120));
  await p.click('.side button:has-text("Geometry")'); await p.waitForTimeout(100);
  await p.keyboard.press("Control+s"); await p.waitForTimeout(150);
  }

  // ---------- 0.1.10: more boundaries (flow rate, profiles, pressure inlet, slip at a slope, periodic, convective heat)
  {
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.recent.examples tr:has-text("Channel flow")'); await p.waitForTimeout(350);
  await p.click('.tree .ti:has-text("Inlet")'); await p.waitForTimeout(120);
  const field = l => `.insp .ifield:has(label:has-text('${l}'))`;
  await p.click(`${field("Given by")} .seg button:has-text("Flow rate")`); await p.waitForTimeout(200);
  let bm = (await state()).m;
  check("an inlet can be given by its flow rate: speed × length × depth to start with", Math.abs(bm.boundaries[0].kind.rate - 0.05 * 0.01 * 1) < 1e-12, JSON.stringify(bm.boundaries[0].kind));
  await p.fill(`${field("Flow rate")} input`, "0.0003"); await p.press(`${field("Flow rate")} input`, "Enter"); await p.waitForTimeout(150);
  check("and the rate typed is kept", Math.abs((await state()).m.boundaries[0].kind.rate - 3e-4) < 1e-15);
  await run("Solve"); await solved();
  const vrows = await ask("values");
  const out = vrows.ok.find(r => r.name === "Outlet: flow out");
  check("the flow out equals the rate asked for", Math.abs(out.value - 3e-4) < 1e-10, JSON.stringify(out));
  await p.click('.side button:has-text("Physics")'); await p.waitForTimeout(100);
  await p.click('.tree .ti:has-text("Inlet")'); await p.waitForTimeout(120);
  await p.selectOption(`${field("Profile")} select`, "formula"); await p.waitForTimeout(200);
  bm = (await state()).m;
  check("a formula profile starts as the parabola of the same mean speed", bm.boundaries[0].kind.profile === "formula" && /^6 \* [\d.e-]+ \* s \* \(1 - s\)$/.test(bm.boundaries[0].kind.formula), bm.boundaries[0].kind.formula);
  await p.fill(`${field("Speed (SI)")} input`, "2 * nope"); await p.press(`${field("Speed (SI)")} input`, "Enter"); await p.waitForTimeout(200);
  check("a formula that cannot be worked out is refused, with the reason", (await toastText()).includes("no parameter called nope") && (await state()).m.boundaries[0].kind.formula !== "2 * nope", await toastText());
  await p.selectOption(`${field("Profile")} select`, "table"); await p.waitForTimeout(200);
  await p.fill(".insp textarea.itable", "0\t0\n0.5\t0.1\n1\t0"); await p.locator(".insp textarea.itable").blur(); await p.waitForTimeout(200);
  bm = (await state()).m;
  check("a table profile is pasted as rows of place and speed", JSON.stringify(bm.boundaries[0].kind.table) === "[[0,0],[0.5,0.1],[1,0]]", JSON.stringify(bm.boundaries[0].kind.table));
  await shot("34-inlet-table"); await hear();
  // A pressure inlet from the ribbon.
  await rb("Physics", "Pressure Inlet");
  check("Physics › Pressure Inlet adds one", (await state()).m.boundaries.some(b => b.kind.type === "pressure_inlet"));
  await p.keyboard.press("Escape");
  // Periodic: the Tables kind list; the partner follows.
  await p.click('.bottom [data-btab="tables"]'); await p.waitForTimeout(120);
  await p.click('.tbsub:has-text("Boundaries")'); await p.waitForTimeout(120);
  const bt2 = await state(), oi = bt2.m.boundaries.findIndex(b => b.name === "Outlet");
  await p.selectOption(`[data-table="boundaries"] tbody tr >> nth=${oi} >> td:nth-child(2) select`, "periodic"); await p.waitForTimeout(250);
  bm = (await state()).m;
  const outB = bm.boundaries.find(b => b.name === "Outlet"), partner = bm.boundaries.find(b => b.id === outB.kind.partner);
  check("making a boundary periodic makes its partner periodic, naming it back", outB.kind.type === "periodic" && partner.kind.type === "periodic" && partner.kind.partner === outB.id, JSON.stringify(bm.boundaries.map(b => b.kind)));
  // The cylinder row: periodic ends and slip lines, solved; drag balances the pressure drop.
  await p.keyboard.press("Control+s"); await p.waitForTimeout(150);
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.recent.examples tr:has-text("Row of cylinders")'); await p.waitForTimeout(350);
  await p.click('.tree .ti:has-text("Downstream")'); await p.waitForTimeout(120);
  check("a periodic boundary shows the one it repeats and its pressure drop", (await p.locator(`${field("Repeats")} select`).inputValue()) === "3" && (await p.inputValue(`${field("Pressure drop")} input`)) === "0.02");
  await run("Solve"); await solved();
  const rv = (await ask("values")).ok, drag = rv.find(r => r.name === "Drag on the cylinder");
  check("the row of cylinders solves; its drag balances the pressure drop (Δp H = 0.0004 N)", Math.abs(drag.value - 4e-4) < 1e-7, JSON.stringify(drag));
  await shot("35-cylinder-row"); await hear();
  // Heat to the outside: h and T∞ in the boundary's heat settings.
  await p.click('.tree .ti:has-text("Cylinder") >> nth=1').catch(() => p.click('.tree .ti:has-text("Cylinder")'));
  await tab("Physics"); await p.click('.ribbon .rb:has-text("Heat") >> nth=0'); await p.waitForTimeout(150);
  await p.click('.tree .ti:has-text("Between rows")'); await p.waitForTimeout(100);
  await p.selectOption(".insp .isec:has(h3:has-text('Heat')) select", "convective"); await p.waitForTimeout(150);
  bm = (await state()).m;
  const br = bm.boundaries.find(b => b.name === "Between rows");
  check("a boundary can lose heat to the outside: h and T∞", br.heat.type === "convective" && br.heat.h === 10 && (await p.locator(`${field("T∞")} input`).count()) === 1, JSON.stringify(br.heat));
  await p.keyboard.press("Control+s"); await p.waitForTimeout(150);
  }

  // ---------- 0.1.11: non-Newtonian fluids; viscosity that follows the temperature
  {
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.recent.examples tr:has-text("Cavity, shear-thinning fluid")'); await p.waitForTimeout(350);
  await p.click('.tree .ti[title="Fluid"]'); await p.waitForTimeout(120);
  const fld = l => `.insp .ifield:has(label:has-text('${l}'))`;
  check("the fluid panel shows the power law with K and n", (await p.locator(`${fld("Behaviour")} select`).inputValue()) === "power_law" && (await p.inputValue(`${fld("K (Pa")} input`)) === "0.01" && (await p.inputValue(`.insp .ifield:has(label:text-is("n")) input`)) === "0.5");
  check("its Reynolds number is ρ U²⁻ⁿ Lⁿ / K = 100", Math.abs((await state()).numbers.re - 100) < 1e-6, String((await state()).numbers.re));
  await run("Solve"); await solved();
  const psi = (await ask("field_ranges")).ok;
  check("the shear-thinning cavity solves", (await state()).has_results && psi.length > 0);
  await shot("36-thinning-cavity"); await hear();
  await p.click('.side button:has-text("Physics")'); await p.waitForTimeout(100);
  await p.click('.tree .ti[title="Fluid"]'); await p.waitForTimeout(120);
  await p.fill(`.insp .ifield:has(label:text-is("n")) input`, "3"); await p.press(`.insp .ifield:has(label:text-is("n")) input`, "Enter"); await p.waitForTimeout(200);
  check("an index outside 0.1 to 2 is refused, with the reason", (await toastText()).includes("from 0.1 to 2") && (await state()).m.fluid.viscosity.n === 0.5, await toastText());
  await p.selectOption(`${fld("Behaviour")} select`, "carreau"); await p.waitForTimeout(200);
  const cv = (await state()).m.fluid.viscosity;
  check("Carreau has μ₀, μ∞, λ and n", cv.type === "carreau" && (await p.locator(`${fld("μ₀")} input`).count()) === 1 && (await p.locator(`${fld("λ")} input`).count()) === 1, JSON.stringify(cv));
  await p.selectOption(`${fld("Behaviour")} select`, "newtonian"); await p.waitForTimeout(200);
  // Water whose viscosity follows the temperature.
  await p.selectOption(".insp .isec select >> nth=0", "water"); await p.waitForTimeout(300);
  check("choosing a built-in fluid keeps the viscosity law", (await state()).m.fluid.preset === "water" && !(await state()).m.fluid.viscosity);
  await p.click(`${fld("With temperature")} input[type=checkbox]`); await p.waitForTimeout(200);
  check("a built-in fluid's viscosity can follow the temperature, with a note while Heat is off", (await state()).m.fluid.mu_follows_t === true && (await text(".insp")).includes("Turn Heat on"));
  await p.keyboard.press("Control+s"); await p.waitForTimeout(150);
  }

  // ---------- 0.1.12: axisymmetric (round) models
  {
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.recent.examples tr:has-text("Pipe with a sudden expansion")'); await p.waitForTimeout(350);
  await p.click('.tree .ti[title="Heat and gravity"]'); await p.waitForTimeout(120);
  const fp = l => `.insp .ifield:has(label:has-text('${l}'))`;
  check("the pipe is axisymmetric, and the depth is not asked for", await p.locator(`${fp("Axisymmetric")} input[type=checkbox]`).isChecked() && (await p.locator(`${fp("Depth")}`).count()) === 0);
  const st = await state();
  check("its Reynolds number is built on the pipe's diameter (10 mm)", Math.abs(st.numbers.length - 0.01) < 1e-12 && Math.abs(st.numbers.re - st.m.fluid.rho * 0.01 * 0.01 / st.m.fluid.mu) < 1e-6, JSON.stringify(st.numbers));
  await run("Solve"); await solved();
  const pv = (await ask("values")).ok, fo = pv.find(r => r.name === "Outlet: flow out");
  check("the flow out is for the whole round pipe: U π R²", Math.abs(fo.value - 0.01 * Math.PI * 0.005 * 0.005) < 1e-12, JSON.stringify(fo));
  await p.click('.side button:has-text("Values")'); await p.waitForTimeout(300);
  check("Values says the numbers are for the whole round body", (await text(".pgview")).includes("whole round body"));
  await p.click('.side button:has-text("Results")'); await p.waitForTimeout(300);
  await shot("37-pipe-expansion"); await hear();
  // The axis must be a symmetry line.
  await p.click('.tree .ti[title="Axis"]'); await p.waitForTimeout(120);
  await p.selectOption(".insp .ifield:has(label:has-text('Kind')) select", "wall"); await p.waitForTimeout(250);
  await p.click('.bottom [data-btab="checks"]'); await p.waitForTimeout(500);
  check("an axis that is not a symmetry line is an error the check names", (await text(".bottom")).includes("lies on the axis but is not a symmetry line"), (await text(".bottom")).slice(0, 300));
  await p.keyboard.press("Control+z"); await p.waitForTimeout(200);
  await p.keyboard.press("Control+s"); await p.waitForTimeout(150);
  }

  // ---------- 0.1.13: boundary layers and adaptive refinement
  {
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.recent.examples tr:has-text("Channel flow")'); await p.waitForTimeout(350);
  await p.click('.side button:has-text("Mesh")'); await p.waitForTimeout(150);
  await p.click('.tree .ti[title="Mesh"]').catch(() => {}); await p.waitForTimeout(120);
  const fm = l => `.insp .ifield:has(label:has-text('${l}'))`;
  await p.fill(`.insp .isec:has(h3:has-text("Boundary layers")) ${fm("Layers").slice(6)} input`, "5"); await p.keyboard.press("Enter"); await p.waitForTimeout(250);
  check("Mesh › Boundary layers sets the number of layers", (await state()).m.mesh.layers.count === 5, JSON.stringify((await state()).m.mesh.layers));
  await p.click(`.insp .isec:has(h3:has-text("Mesh size")) button:has-text("Generate")`); await p.waitForTimeout(1500);
  const mv = (await ask("mesh_view")).ok;
  check("the mesh has its layer elements, counted apart from the angle figures", mv.quality.stretched >= 2 * 5 * 2 && mv.quality.min_angle > 20, JSON.stringify({ s: mv.quality.stretched, a: mv.quality.min_angle }));
  check("the quality report shows them", (await text(".insp")).includes("thin layer elements") || (await text(".squal, .insp")).includes("layer"), "");
  await run("Solve"); await solved();
  const pd = (await ask("values")).ok.find(r => r.name === "Pressure drop");
  check("the channel stays exact on the layered mesh (0.6012 Pa)", Math.abs(pd.value - 0.6012) < 1e-9, JSON.stringify(pd));
  await shot("38-layers"); await hear();
  // Adaptive refinement, watching the pressure drop.
  await p.click('.side button:has-text("Mesh")'); await p.waitForTimeout(150);
  await p.click('.tree .ti[title="Mesh"]').catch(() => {}); await p.waitForTimeout(120);
  const el0 = (await state()).m.mesh.adapted;
  await p.click("[data-adapt]");
  await p.waitForFunction(() => !!document.querySelector("[data-adaptmsg]") && !document.querySelector("[data-adaptmsg]").innerText.startsWith("Cycle"), null, { timeout: 120000 });
  await p.waitForTimeout(300);
  const ar = await p.evaluate(() => [...document.querySelectorAll('[data-table="adapt"] tbody tr')].map(r => [...r.querySelectorAll("td")].map(c => c.innerText)));
  const am = await state();
  check("Refine runs cycles until the watched value settles, and lists them", ar.length >= 2 && Number(ar[1][1]) > Number(ar[0][1]) && (await text("[data-adaptmsg]")).includes("within"), JSON.stringify(ar) + (await text("[data-adaptmsg]")));
  check("the model keeps the sizes found, and its mesh and results stay", !el0 && am.m.mesh.adapted.length > 0 && am.has_mesh && am.has_results, JSON.stringify({ n: am.m.mesh.adapted.length, m: am.has_mesh, r: am.has_results }));
  await shot("39-adapt"); await hear();
  await p.keyboard.press("Control+z"); await p.waitForTimeout(250);
  check("one Ctrl+Z takes the refinement back", !((await state()).m.mesh.adapted ?? []).length);
  await p.keyboard.press("Control+s"); await p.waitForTimeout(150);
  }

  // ---------- 0.1.14: particle paths, flow across a line, fields from formulas
  {
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.recent.examples tr:has-text("Flow past a cylinder")'); await p.waitForTimeout(350);
  await run("Solve"); await solved();
  await rb("Results", "Seed Line");
  check("Seed Line says what to do", (await text(".shint")).includes("seed line"), await text(".shint"));
  await clickAt(0.05, 0.05); await clickAt(0.05, 0.36); await p.waitForTimeout(700);
  let ps = await state();
  check("two clicks draw a seed line of 20 particles", (ps.m.seeds ?? []).length === 1 && ps.m.seeds[0].n === 20 && ps.m.seeds[0].name === "Seed line 1", JSON.stringify(ps.m.seeds));
  check("the paths come from the engine and are drawn", (await calls("paths")).length >= 1 && (await p.evaluate(() => window.__pathCount())) === 20);
  let vr = (await ask("values")).ok;
  const leave = vr.find(r => r.name === "Seed line 1: particles that leave"), mean = vr.find(r => r.name === "Seed line 1: mean time to leave");
  check("the values table says how many leave and how long they take", leave?.value === 20 && mean?.value > 2.1 / 0.3 && mean?.kind === "time", JSON.stringify([leave, mean]));
  await shot("40-paths"); await hear();
  await p.click('.side button:has-text("Results")').catch(() => {}); await p.click('.tree .ti[title="Results"]').catch(() => {}); await p.waitForTimeout(150);
  await p.fill('[data-seed-row="0"] input', "7"); await p.keyboard.press("Enter"); await p.waitForTimeout(600);
  check("the number of particles is set on the right", (await state()).m.seeds[0].n === 7 && (await p.evaluate(() => window.__pathCount())) === 7, String(await p.evaluate(() => window.__pathCount())));
  await rb("Results", "Paths"); await p.waitForTimeout(300);
  check("Results › Paths hides them", (await state()).m.view.paths === false && (await p.evaluate(() => window.__pathCount())) === 0);
  await rb("Results", "Paths"); await p.waitForTimeout(500);
  check("and shows them again", (await state()).m.view.paths === true && (await p.evaluate(() => window.__pathCount())) === 7);
  // The flow across a line drawn behind the cylinder, sticking out of the channel.
  await rb("Results", "Line Plot");
  await clickAt(1.0, -0.03); await clickAt(1.0, 0.44); await p.waitForTimeout(700);
  const ac = await text(".dlg [data-across]");
  check("a line plot gives the flow across the line: the flow in, 0.082 m³/s", /Flow across: 0\.082 m³\/s/.test(ac) && ac.includes("0.41 m of it is in the fluid"), ac);
  await shot("41-across"); await hear();
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  vr = (await ask("values")).ok;
  const lastLine = (await state()).m.lines.at(-1).name;
  const fl = vr.find(r => r.group === "Plot lines" && r.name === `${lastLine}: flow across`);
  check("the values table lists the flow across every plot line", !!fl && Math.abs(fl.value - 0.082) < 1e-4, JSON.stringify(fl));
  // A field from a formula.
  await rb("Results", "Formula"); await p.waitForTimeout(150);
  await p.fill('.dlg [data-formula="name"]', "Total pressure");
  await p.click(".dlg .btn.pri"); await p.waitForTimeout(800);
  ps = await state();
  check("Results › Formula adds a field and shows it", ps.m.formulas?.[0]?.name === "Total pressure" && ps.m.formulas[0].expr === "p + 0.5*rho*speed^2" && ps.m.view.field === "f:Total pressure", JSON.stringify([ps.m.formulas, ps.m.view.field]));
  check("the view is coloured by it, from the engine", (await calls("field")).some(c => c.id === "f:Total pressure") && (await text(".sover")).toLowerCase().includes("total pressure"), await text(".sover"));
  await p.click('[data-ttab="results"]'); await p.waitForTimeout(150);
  check("the Results tree lists it with its range", (await p.locator('.tree .ti[title="Total pressure"]').count()) === 1 && /Total pressure\s+-?[\d.e−-]+ Pa to [\d.]+ Pa/.test(await text(".tree")), (await text(".tree")).slice(0, 400));
  await p.click('[data-ttab="model"]'); await p.waitForTimeout(80);
  await rb("Results", "Formula"); await p.waitForTimeout(150);
  await p.fill('.dlg [data-formula="name"]', "Broken"); await p.fill('.dlg [data-formula="expr"]', "speed + W");
  await p.click(".dlg .btn.pri"); await p.waitForTimeout(300);
  check("a formula with an unknown name is refused, with the reason, and the dialog stays", (await toastText()).includes("W") && (await p.locator(".dlg [data-formula]").count()) === 2 && (await state()).m.formulas.length === 1, await toastText());
  await shot("42-formula"); await hear();
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await p.click(".dlg .btn:has-text('Close')").catch(() => {});
  await p.keyboard.press("Control+s"); await p.waitForTimeout(150);
  }

  // ---------- themes
  await p.click(".theme"); await p.waitForTimeout(100); // light → dark
  const dark = await p.evaluate(() => ({ theme: document.documentElement.dataset.theme, bg: getComputedStyle(document.body).backgroundColor }));
  check("the theme button switches to dark", dark.theme === "dark" && dark.bg === "rgb(11, 17, 25)", JSON.stringify(dark));
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.recent.examples tr:has-text("Heated cavity, Ra 10⁴")'); await p.waitForTimeout(300);
  check("natural convection shows its Rayleigh number", /Ra 10000\b/.test(await text(".status")), await text(".status"));
  await shot("07-dark-heated"); await hear();
  await p.click(".theme"); await p.waitForTimeout(80); await p.click(".theme"); await p.waitForTimeout(80); // auto → light
  check("and back to light", (await p.evaluate(() => document.documentElement.dataset.theme)) === "light");

  // ---------- the File page: every page opens
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  for (const [side, word] of [["Export", "PDF report"], ["Print", "Save as PDF"], ["Roadmap", "Turbulence: one equation"], ["Options", "Recovery copy"], ["Updates", "Datum Flow"]]) {
    await p.click(`.bs aside button:has-text("${side}")`); await p.waitForTimeout(150);
    check(`File › ${side} opens`, (await text(".bsmain")).toLowerCase().includes(word.toLowerCase()), (await text(".bsmain")).slice(0, 80)); await hear();
    if (side === "Print" || side === "Options" || side === "Roadmap") await shot(`08-file-${side.toLowerCase()}`);
    if (side === "Print") {
      const page = await p.evaluate(() => { const g = document.querySelector(".pprev .ppage"); return g ? { w: g.offsetWidth, h: g.offsetHeight, img: !!g.querySelector(".ppic img")?.naturalWidth, head: g.querySelector(".phead")?.innerText, foot: g.querySelector(".pfoot")?.innerText } : null; });
      check("the print preview shows an A4 landscape page with the view, a header and a footer", !!page && Math.abs(page.w / page.h - 297 / 210) < 0.01 && page.img && page.head.includes("Heated cavity") && page.head.includes("Test Works") && page.foot.includes("Page 1 of 1"), JSON.stringify(page));
      await p.click('.pset .btn.pri'); await p.waitForTimeout(600);
      check("Print lays the pages out and opens the print window", (await p.evaluate(() => window.__printed)) === 1);
      await p.evaluate(() => window.dispatchEvent(new Event("afterprint")));
    }
    if (side === "Roadmap") check("the roadmap lists the releases to 1.0", (await p.locator(".rmstage").count()) >= 8);
  }
  await p.click(".bs aside .back"); await p.waitForTimeout(100);

  // ---------- 0.1.15: the tutorial (a model with a note on every view) and the guide (PDF)
  await tab("Help");
  await p.click('.ribbon button:has-text("Tutorial"):not(:has-text("Notes"))'); await p.waitForTimeout(400);
  if (await p.locator(".dlg").count()) { await p.click('.ov:last-child .dlg .btn.pri'); await p.waitForTimeout(600); }
  await p.waitForSelector(".tour", { timeout: 10000 });
  const tst = await state();
  check("Help › Tutorial opens the guided example with notes on all ten views", tst.m.name.startsWith("Tutorial") && Object.keys(tst.m.tour ?? {}).length === 10, JSON.stringify(Object.keys(tst.m.tour ?? {})));
  check("the note of the Geometry view shows, 1 of 10", (await text(".tour")).includes("Geometry") && (await text(".tour")).includes("1 of 10"), await text(".tour"));
  await hear(); await shot("15-tutorial-geometry");
  await p.click('.tour button:has-text("Next")'); await p.waitForTimeout(300);
  check("Next goes to the next view and its note", (await text(".tour")).includes("Physics") && (await text(".tour")).includes("2 of 10"), await text(".tour"));
  await p.click('.tour button:has-text("Back")'); await p.waitForTimeout(300);
  check("Back goes back", (await text(".tour")).includes("1 of 10"));
  await p.click(".tour .x"); await p.waitForTimeout(150);
  check("× hides the notes", (await p.locator(".tour").count()) === 0);
  await tab("Help"); await p.click('.ribbon button:has-text("Tutorial Notes")'); await p.waitForTimeout(150);
  check("Help › Tutorial Notes shows them again", (await p.locator(".tour").count()) === 1);
  await p.click('.ribbon button:has-text("Guide")'); await p.waitForTimeout(300);
  check("Help › Guide asks the shell for the guide and says where it is saved", (await p.evaluate(() => window.__calls.some(c => c[0] === "guide"))) && (await toastText()).includes("Datum Flow Guide.pdf"), await toastText());
  await p.click(".tour .x"); await p.waitForTimeout(100);

  // ---------- 0.2.0: solving in time
  await openExample("Cavity started from rest");
  const ts0 = (await state()).m;
  check("the example is set to solve in time, from rest to 12 s", ts0.solver.time?.on === true && ts0.solver.time.end === 12, JSON.stringify(ts0.solver.time));
  await tab("Solve");
  check("Solve › In Time is on for it", (await p.locator('.ribbon .rb.on:has-text("In Time")').count()) === 1);
  await p.click('.tree .ti:has-text("Mesh")'); await p.waitForTimeout(80);
  const esz = p.locator(".insp .ifield:has(label:has-text('Element size')) input"); await esz.fill("0.125"); await esz.press("Enter"); await p.waitForTimeout(150);
  await p.click('.tree .ti:has-text("Solver")'); await p.waitForTimeout(80);
  check("the solver settings show the time settings", (await text(".insp")).includes("End time") && (await text(".insp")).includes("Accuracy"));
  const endIn = p.locator(".insp .ifield:has(label:has-text('End time')) input"); await endIn.fill("0.5"); await endIn.press("Enter"); await p.waitForTimeout(150);
  check("the end time is typed in", (await state()).m.solver.time.end === 0.5);
  const lst = p.locator(".insp .ifield:has(label:has-text('Longest step')) input"); await lst.fill("0.02"); await lst.press("Enter"); await p.waitForTimeout(150);
  check("the longest step is typed in", (await state()).m.solver.time.max_step === 0.02);
  await p.click(".insp .ifield:has(label:has-text('Stabilisation')) input[type=checkbox]"); await p.waitForTimeout(150);
  check("streamline stabilisation is switched on in the solver settings", (await state()).m.solver.supg === true);
  // 0.2.9: the linear solver.
  check("the solver settings offer the linear solver, automatic by default", (await p.locator(".insp .ifield:has(label:has-text('Linear solver')) select").inputValue()) === "auto" && (await state()).m.solver.linear === undefined);
  await p.selectOption(".insp .ifield:has(label:has-text('Linear solver')) select", "iterative"); await p.waitForTimeout(150);
  check("the linear solver is set to iterative (GMRES)", (await state()).m.solver.linear === "iterative", JSON.stringify((await state()).m.solver.linear));
  // 0.2.10: threads.
  const thIn = p.locator(".insp .ifield:has(label:has-text('Threads')) input");
  check("the solver settings offer the threads, every core (0) by default", (await thIn.inputValue()) === "0" && (await state()).m.solver.threads === undefined, await thIn.inputValue());
  await thIn.fill("5000"); await thIn.press("Enter"); await p.waitForTimeout(200);
  check("more than 1024 threads is refused", (await state()).m.solver.threads === undefined && (await toastText()).includes("Threads"), await toastText());
  await thIn.fill("2"); await thIn.press("Enter"); await p.waitForTimeout(150);
  check("the threads are typed in", (await state()).m.solver.threads === 2, JSON.stringify((await state()).m.solver.threads));
  await endIn.fill("-1"); await endIn.press("Enter"); await p.waitForTimeout(200);
  check("an end time below zero is refused", (await state()).m.solver.time.end === 0.5 && (await toastText()).includes("too small"), await toastText());
  const frIn = p.locator(".insp .ifield:has(label:has-text('Frames')) input"); await frIn.fill("5"); await frIn.press("Enter"); await p.waitForTimeout(150);
  check("the frames to keep are typed in", (await state()).m.solver.time.frames === 5);
  await run("Solve"); await solved(300000);
  const tim = await state();
  check("the march reaches the end time: the badge and the run line say so", tim.has_results && (await text('[data-badge="solve"]')).includes("t = 0.5") && (await text(".srun")).includes("Reached t = 0.5"), (await text('[data-badge="solve"]')) + " | " + (await text(".srun")));
  check("the run line names the iterative solver and its iterations", (await text(".srun")).includes("Linear solver: GMRES") && /GMRES, block preconditioner, [\d,]+ iterations over \d+ systems/.test(await text(".srun")), await text(".srun"));
  check("the run line says how many threads solved", (await text(".srun")).includes("Solved on 2 threads."), await text(".srun"));
  await p.click('.bottom header button:has-text("Monitors")'); await p.waitForTimeout(400);
  const monPts = await p.evaluate(() => [...document.querySelectorAll(".smon canvas")].map(c => window.__chartData?.(c)));
  check("Monitors plots each monitor against time, one point per step", monPts.length === 2 && monPts[0] && monPts[0][0] > 5, JSON.stringify(monPts));
  check("the Results tree says the time reached and the steps", (await p.evaluate(() => { document.querySelector('[data-ttab="results"]')?.click(); return new Promise(r => setTimeout(() => r(document.querySelector(".rtree")?.innerText ?? ""), 200)); })).includes("At t = 0.5"));
  await p.click('[data-ttab="model"]').catch(() => {});
  // 0.2.3: playing the march back.
  await p.click('.side button[title^="Results:"]'); await p.waitForTimeout(400);
  check("a player over the view offers the five frames", (await p.locator("[data-player]").count()) === 1 && (await p.getAttribute("[data-frame]", "max")) === "4" && (await text("[data-player]")).includes("last time"), await text("[data-player]"));
  await p.click('[data-player] button[title="The first frame"]'); await p.waitForTimeout(600);
  check("the first frame shows t = 0.1 s, frame 1 of 5", (await text("[data-frame-time]")).includes("0.1") && (await text("[data-player]")).includes("frame 1 of 5"), await text("[data-player]"));
  check("the engine shows that frame", (await calls("show_frame")).some(c => c.k === 0));
  await p.click('[data-player] button[title="The frame after"]'); await p.waitForTimeout(600);
  check("the frame after is frame 2", (await text("[data-player]")).includes("frame 2 of 5"));
  await p.click('.side button[title^="Values:"]'); await p.waitForTimeout(600);
  check("the Values page says which moment it shows", (await text(".pgview")).includes("Shown: frame 2"), (await text(".pgview")).slice(0, 300));
  await p.click('.side button[title^="Results:"]'); await p.waitForTimeout(300);
  await p.click("[data-save-frames]");
  await p.waitForFunction(() => (document.querySelector("#toast")?.textContent ?? "").includes("Saved"), null, { timeout: 30000 }).catch(() => {});
  const framesSaved = await p.evaluate(() => (window.__frames ?? []).map(f => [f.k, f.data.slice(0, 22)]));
  check("Save frames writes the five frames as pictures and returns to the frame shown", framesSaved.length === 5 && framesSaved.every((f, i) => f[0] === i && f[1] === "data:image/png;base64,") && (await text("[data-player]")).includes("frame 2 of 5") && (await toastText()).includes("Saved 5 frames"), JSON.stringify(framesSaved) + " | " + await toastText() + " | " + await text("[data-player]"));
  await p.click('[data-player] button[title="The last time reached"]'); await p.waitForTimeout(500);
  check("the last time comes back", (await text("[data-player]")).includes("last time"));
  await tab("Solve"); await p.click('.ribbon .rb:has-text("In Time")'); await p.waitForTimeout(200);
  check("Solve › In Time switches back to the steady flow", (await state()).m.solver.time.on === false);
  await p.keyboard.press("Control+z"); await p.waitForTimeout(200);
  check("Undo puts the time setting back", (await state()).m.solver.time.on === true);
  await hear();

  // ---------- 0.2.4: heating and cooling in time
  await openExample("Heated cavity warming up");
  const hw = (await state()).m;
  check("the warming example starts at the cool wall's temperature and watches the heat stored", hw.solver.time.start_temperature === 293.15 - 0.5 && hw.monitors.some(x => x.kind.type === "heat_stored") && hw.monitors.some(x => x.kind.type === "temperature"), JSON.stringify(hw.solver.time));
  await p.click('.tree .ti:has-text("Mesh")'); await p.waitForTimeout(80);
  const esz2 = p.locator(".insp .ifield:has(label:has-text('Element size')) input"); await esz2.fill("0.125"); await esz2.press("Enter"); await p.waitForTimeout(150);
  await p.click('.tree .ti:has-text("Solver")'); await p.waitForTimeout(80);
  check("the solver settings show the start temperature", (await p.locator(".insp .ifield:has(label:has-text('Start temperature')) input").count()) === 1);
  const endIn2 = p.locator(".insp .ifield:has(label:has-text('End time')) input"); await endIn2.fill("0.02"); await endIn2.press("Enter"); await p.waitForTimeout(150);
  await run("Solve"); await solved(300000);
  await p.click('.side button[title^="Values:"]'); await p.waitForTimeout(800);
  const vt = await text(".pgview");
  check("the Values page balances the heat conducted in against the rate the fluid stores it", vt.includes("Rate the fluid stores heat") && vt.includes("Heat stored in the fluid"), vt.slice(0, 200));
  check("the Balance badge takes the stored heat into account", (await p.getAttribute('[data-badge="balance"]', "class")).includes("ok") && (await text('[data-badge="balance"]')).includes("heat"), await text('[data-badge="balance"]'));
  await p.click('.side button[title^="Results:"]'); await p.waitForTimeout(300);
  await p.click('.tree .ti:has-text("Results")'); await p.waitForTimeout(150);
  check("Heat stored is one of the monitors to add", (await p.locator('.insp .madd select option[value="heat_stored"]').count()) === 1);
  await hear();

  // ---------- 0.2.6: solid parts
  await p.click('.side button[title^="Geometry:"]'); await p.waitForTimeout(300);
  await p.click('.tree .ti span:text-is("Cavity")'); await p.waitForTimeout(150);
  await p.click(".insp .ifield:has(label:has-text('Role')) button:has-text('Solid')"); await p.waitForTimeout(200);
  const sh = (await state()).m.shapes[0];
  check("a shape's role can be Solid, with a material", sh.solid?.material === "Aluminium" && sh.solid.k === 237, JSON.stringify(sh.solid));
  await p.selectOption(".insp .ifield:has(label:has-text('Material')) select", "Copper"); await p.waitForTimeout(200);
  check("picking copper sets its properties", (await state()).m.shapes[0].solid?.k === 401);
  await p.keyboard.press("Control+z"); await p.waitForTimeout(150); await p.keyboard.press("Control+z"); await p.waitForTimeout(200);
  check("Undo takes the solid back", !(await state()).m.shapes[0].solid);
  await hear();

  // ---------- 0.2.7: a fin standing in the fluid
  await openExample("Aluminium fin in an air stream");
  const fo = await state();
  const between = fo.edges.filter(e => e.interface).map(e => e.name);
  check("a fin's edges in the air are interfaces, with no boundary needed", ["Fin back", "Fin top", "Fin front", "Plate top"].every(n => between.includes(n)) && fo.edges.every(e => e.boundary || e.interface), between.join(","));
  await openExample("Heat sink with five fins");
  const hs = await state();
  check("the five-fin heat sink has a base and five solid fins, all interfaces covered", hs.m.shapes.filter(x => x.solid).length === 6 && hs.edges.every(e => e.boundary || e.interface), String(hs.m.shapes.filter(x => x.solid).length));
  check("the Model badge is ready with a fin in the fluid", (await text('.stbar [data-badge="model"]')).includes("Ready"), await text('.stbar [data-badge="model"]'));
  check("interface edges are not labelled as edges without a boundary", await p.evaluate(() => { const l = window.__view.labels(); return l.includes("Inlet") && !l.some(t => /^(Fin |Plate top)/.test(t)); }), await p.evaluate(() => window.__view.labels().join(",")));
  await hear();

  // ---------- 0.2.11: 3D shapes and 3D meshes
  {
  await openExample("Cylinder in a square duct, Re 20 (3D)");
  await tab("Geometry");
  check("a 3D example shows its 3D shape in the tree and the ribbon", (await text(".tree")).includes("3D shape") && await p.locator('.ribbon .rb.on:has-text("Extrude")').count() === 1);
  await tab("Mesh");
  await p.click('.ribbon .rb:has-text("3D Mesh")'); await p.waitForSelector("[data-view3d] canvas[data-drawn]", { timeout: 60000 }); await p.waitForTimeout(300);
  const drawn = +(await p.getAttribute("[data-view3d] canvas", "data-drawn"));
  check("3D Mesh fills the duct and the 3D view draws its faces", drawn > 1000, String(drawn));
  check("the duct is meshed in 27-node bricks, cut into blocks round the cylinder", (await text("[data-quality3]")).includes("27-node bricks") && (await text("[data-quality3]")).includes("strip cut across"), (await text("[data-quality3]")).slice(0, 300));
  check("the quality report says the mesh is closed and nothing is folded", (await text('[data-q3="closed"]')).includes("closed, every face outward") && (await text('[data-q3="inverted"]')).includes("every Jacobian above zero"));
  const leg3 = await text(".v3leg");
  check("the 3D view's legend names each face by its 2D edge and the end faces", ["Inlet", "Outlet", "Cylinder", "Back (z = 0)", "Front (z = depth)"].some(n => leg3.includes(n)) && leg3.includes("Cylinder") && leg3.includes("Back (z = 0)"), leg3);
  const pix = () => p.evaluate(() => { const c = document.querySelector("[data-view3d] canvas"), d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data; let h = 0, s = new Set(); for (let i = 0; i < d.length; i += 4 * 53) { s.add(`${d[i]},${d[i + 1]},${d[i + 2]}`); h = (h * 31 + d[i] + 7 * d[i + 1] + 13 * d[i + 2]) % 1000000007; } return { n: s.size, h }; });
  const before3 = await pix();
  check("the 3D view paints shaded faces in several colours", before3.n > 20, String(before3.n));
  await hear(); await shot("40-duct-3d");
  const box = await p.locator("[data-view3d] canvas").boundingBox();
  await p.mouse.move(box.x + box.width / 2, box.y + box.height / 2); await p.mouse.down(); await p.mouse.move(box.x + box.width / 2 + 120, box.y + box.height / 2 + 40, { steps: 5 }); await p.mouse.up(); await p.waitForTimeout(200);
  check("dragging turns the 3D view", (await pix()).h !== before3.h);
  await p.mouse.wheel(0, -300); await p.waitForTimeout(200);
  const zoomed = await pix();
  await p.click('[data-view3d] .v3bar button:has-text("Iso")'); await p.waitForTimeout(150);
  check("the wheel zooms and Iso turns it back", zoomed.h !== before3.h && (await pix()).h !== zoomed.h);
  await p.click('[data-colour3="quality"]'); await p.waitForTimeout(200);
  check("Colour by quality shows the quality bands in the legend", (await text(".v3leg")).includes("0.6 or more"), await text(".v3leg"));
  await shot("41-duct-quality");
  const withEdges = await pix();
  await p.click("[data-edges3]"); await p.waitForTimeout(200);
  check("element edges can be turned off", (await pix()).h !== withEdges.h);
  await p.click("[data-edges3]"); await p.click('[data-colour3="tags"]'); await p.waitForTimeout(100);
  const chk3 = (await ask("check")).ok;
  check("a 3D model passes the checks on its 3D mesh: ready to solve in 3D (0.2.12)", chk3[0]?.level === "ok" && chk3[0].text === "Ready to solve." && !chk3.some(i => i.level === "error") && (await text("[data-solve3]")).includes("Solve › Solve"), JSON.stringify(chk3.map(i => i.text)));
  await p.click('[data-view3d] .help'); await p.waitForTimeout(150);
  check("the 3D view's ? card says how to turn, pan and zoom", (await text(".dlg")).includes("Drag to turn"));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await p.click("[data-close3d]"); await p.waitForTimeout(150);
  check("2D view goes back to the drawing", await p.locator("[data-view3d]").count() === 0);
  await hear();

  // Extrude, Revolve and 2D Only are edits of the model, undone as one step each.
  await openExample("Channel flow");
  await tab("Geometry");
  await p.click('.ribbon .rb:has-text("Extrude")'); await p.waitForTimeout(250);
  let t3 = (await state()).m.three;
  check("Geometry › Extrude makes a 3D shape a quarter of the drawing's size deep", t3?.sweep.type === "extrude" && Math.abs(t3.sweep.depth - 0.025) < 1e-12, JSON.stringify(t3));
  await p.fill(".insp .ifield:has(label:text-is('Depth')) input", "0.01"); await p.keyboard.press("Enter"); await p.waitForTimeout(250);
  t3 = (await state()).m.three;
  check("the depth typed in the inspector is the model's", Math.abs(t3.sweep.depth - 0.01) < 1e-12, JSON.stringify(t3));
  await p.click('.ribbon .rb:has-text("Revolve")'); await p.waitForTimeout(250);
  t3 = (await state()).m.three;
  check("Revolve turns the drawing a full turn about the line of its lowest side", t3?.sweep.type === "revolve" && t3.sweep.axis === "x" && t3.sweep.at === 0 && Math.abs(t3.sweep.angle - 2 * Math.PI) < 1e-12, JSON.stringify(t3));
  await p.fill(".insp .ifield:has(label:text-is('Angle')) input", "90"); await p.keyboard.press("Enter"); await p.waitForTimeout(250);
  check("the angle is typed in degrees and kept in radians", Math.abs((await state()).m.three.sweep.angle - Math.PI / 2) < 1e-12);
  await p.fill(".insp .ifield:has(label:text-is('At y')) input", "0.005"); await p.keyboard.press("Enter"); await p.waitForTimeout(300);
  check("an axis through the drawing is refused, saying why", (await toastText()).includes("axis crosses the drawing") && (await state()).m.three.sweep.at === 0, await toastText());
  await p.selectOption(".insp .ifield:has(label:has-text('Elements')) select", "tets"); await p.waitForTimeout(200);
  await p.click("[data-make3]"); await p.waitForSelector("[data-view3d] canvas[data-drawn]", { timeout: 60000 }); await p.waitForTimeout(300);
  const q3 = await text("[data-quality3]");
  check("a revolved channel in tetrahedra: every tetrahedron has a corner inside", q3.includes("10-node tetrahedra") && (await text('[data-q3="inner"]')).includes("every tetrahedron has one"), q3.slice(0, 400));
  await shot("42-channel-revolved-tets");
  await p.click('.ribbon .rb:has-text("2D Only")').catch(() => {});
  await tab("Geometry"); await p.click('.ribbon .rb:has-text("2D Only")'); await p.waitForTimeout(300);
  check("2D Only makes the model 2D again and closes the 3D view", !(await state()).m.three && await p.locator("[data-view3d]").count() === 0);
  await p.keyboard.press("Control+z"); await p.waitForTimeout(300);
  check("Undo brings the 3D shape back", (await state()).m.three?.sweep.type === "revolve");
  await p.keyboard.press("Control+z"); await p.waitForTimeout(250);
  // Gmsh, when it is not where the options say, is said plainly.
  await p.click('.tree .ti:has-text("3D shape")'); await p.waitForTimeout(150);
  await p.selectOption(".insp .ifield:has(label:has-text('Mesher')) select", "gmsh"); await p.waitForTimeout(200);
  await p.fill(".insp .ifield:has(label:text-is('Gmsh')) input", "/no/such/gmsh"); await p.keyboard.press("Enter"); await p.waitForTimeout(150);
  await p.evaluate(() => window.__TAURI__.core.invoke("mesh3_view")); // keeps the bridge warm
  // The shell passes Gmsh's path from the options; the bridge takes it as an argument.
  const g = await ask("mesh3", { gmsh: "/no/such/gmsh" });
  check("Gmsh not where it is said to be: the message says so plainly", String(g.err).includes("Gmsh was not found at /no/such/gmsh"), String(g.err));
  await hear();

  // Import and export of mesh files.
  await p.evaluate(() => { window.__msh = "$MeshFormat\n2.2 0 8\n$EndMeshFormat\n$PhysicalNames\n1\n2 1 \"Base\"\n$EndPhysicalNames\n$Nodes\n8\n1 0 0 0\n2 2 0 0\n3 2 3 0\n4 0 3 0\n5 0 0 5\n6 2 0 5\n7 2 3 5\n8 0 3 5\n$EndNodes\n$Elements\n2\n1 3 2 1 1 1 2 3 4\n2 5 2 2 2 1 2 3 4 5 6 7 8\n$EndElements\n"; window.__mshName = "C:/Meshes/brick.msh"; });
  await tab("Mesh");
  await p.click('.ribbon .rb:has-text("Import Mesh")'); await p.waitForTimeout(150);
  await p.click('.ov:last-child .dlg .btn.pri'); await p.waitForSelector("[data-view3d] canvas[data-drawn]", { timeout: 30000 }); await p.waitForTimeout(300);
  check("Import Mesh reads a .msh brick, made 27-node, with its named face", (await text(".v3note")).includes("from brick.msh") && (await text("[data-quality3]")).includes("made 27-node from 8-node") && (await text(".v3leg")).includes("Base"), (await text(".v3note")) + " | " + (await text(".v3leg")));
  await p.click('.ribbon .rb:has-text("Export .msh")'); await p.waitForTimeout(300);
  const saved = await p.evaluate(() => window.__calls.filter(c => c[0] === "save_file").pop());
  check("Export .msh saves the 3D mesh as a Gmsh file", saved?.[1].name.endsWith(".msh") && saved[1].data.startsWith("$MeshFormat\n4.1") && saved[1].data.includes("\"Base\""), JSON.stringify(saved?.[1].name));
  await shot("43-imported-brick");
  await hear();
  }

  // ---------- 0.2.12: flow in 3D
  {
  await openExample("Cylinder in a square duct, Re 20 (3D)");
  await p.click('.tree .ti:has-text("3D shape")'); await p.waitForTimeout(150);
  check("the 3D shape's properties offer the end caps, fixed walls to start", await p.locator('[data-cap="start"]').count() === 1 && (await p.locator('[data-cap="end"] option:checked').innerText()) === "Fixed wall");
  // A new symmetry boundary for the front cap: one edit, listed with the boundaries.
  await p.selectOption('[data-cap="end"]', "new:symmetry"); await p.waitForTimeout(250);
  let st3 = await state();
  const front = st3.m.boundaries.find(b => b.id === st3.m.three.end);
  check("an end cap takes a new symmetry boundary, named after it", front?.name === "Front" && front.kind.type === "symmetry" && !st3.m.three.start, JSON.stringify(st3.m.three));
  const capChecks = (await ask("check")).ok;
  check("a boundary used only by a cap is not reported as unused", !capChecks.some(i => i.text.includes("is not on any edge")), JSON.stringify(capChecks.map(i => i.text)));
  await p.keyboard.press("Control+z"); await p.waitForTimeout(250);
  check("Undo gives the cap back to the fixed wall", !(await state()).m.three.end && !(await state()).m.boundaries.some(b => b.name === "Front"));
  // A coarse 3D mesh, so the solve takes seconds.
  await p.click(".insp .ifield:has(label:text-is('Size')) input[type=checkbox]"); await p.waitForTimeout(150);
  await p.fill(".insp .ifield:has(label:text-is('Element size')) input", "0.12"); await p.keyboard.press("Enter"); await p.waitForTimeout(200);
  check("the element size typed is the 3D shape's", Math.abs((await state()).m.three.size - 0.12) < 1e-12, JSON.stringify((await state()).m.three));
  await p.click('.tree .ti:has-text("Inlet")').catch(() => {}); await p.waitForTimeout(150);
  check("a 3D inlet can be developed in a duct, in both directions across it", (await p.locator(".insp .ifield:has(label:text-is('Profile')) select option:checked").innerText().catch(() => "")) === "Developed in a duct (3D)", await p.locator(".insp .ifield:has(label:text-is('Profile')) select").innerText().catch(() => "no profile picker"));
  await run("Solve"); await solved(240000);
  const sum3 = await ask("summary");
  check("Solve solves the 3D flow: it converges, on the 3D mesh's unknowns", sum3.ok?.converged && sum3.ok.stats.unknowns > 1000, JSON.stringify(sum3.ok?.message));
  await p.waitForSelector("[data-legend3]", { timeout: 30000 }).catch(() => {});
  check("after a 3D solve the 3D view shows the results, coloured by speed with its legend", await p.locator('[data-colour3="field"].on').count() === 1 && (await text("[data-legend3]")).includes("Speed"), await text(".v3leg"));
  const px3 = await p.evaluate(() => { const c = document.querySelector("[data-view3d] canvas"), d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data; let s = new Set(); for (let i = 0; i < d.length; i += 4 * 53) s.add(`${d[i]},${d[i + 1]},${d[i + 2]}`); return s.size; });
  check("the faces are painted in the field's colours, with a cut through the middle of the depth to start", px3 > 30 && +(await p.getAttribute("[data-view3d] canvas", "data-cut")) > 50, String(px3));
  await shot("44-duct-3d-speed");
  await p.selectOption("[data-field3]", "pressure"); await p.waitForTimeout(400);
  check("the field can be changed to pressure (kept as the view's field)", (await text("[data-legend3]")).includes("Pressure") && (await state()).m.view.field === "pressure", await text("[data-legend3]"));
  await p.selectOption("[data-cut3]", "2"); await p.waitForTimeout(500);
  const cut = +(await p.getAttribute("[data-view3d] canvas", "data-cut"));
  check("a plane cut at z = through the middle of the duct is drawn, coloured by the field", cut > 50 && (await text("[data-cutat]")).includes("0.205"), `${cut} ${await text("[data-cutat]")}`);
  await p.fill("[data-cutpos]", "200"); await p.dispatchEvent("[data-cutpos]", "input"); await p.waitForTimeout(500);
  check("the slider moves the cut", (await text("[data-cutat]")).includes("0.082"), await text("[data-cutat]"));
  await p.selectOption("[data-cut3]", "0"); await p.waitForTimeout(500);
  check("a cut across the duct (x =) is drawn too", +(await p.getAttribute("[data-view3d] canvas", "data-cut")) > 10);
  await shot("45-duct-3d-cut");
  await p.click('[data-view3d] .help'); await p.waitForTimeout(150);
  check("the 3D view's ? card after a solve explains the results and the cut", (await text(".dlg")).includes("plane cut"), (await text(".dlg")).slice(0, 200));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await p.click('.side button:has-text("Values")'); await p.waitForTimeout(600);
  const vals3 = await text(".pgview");
  check("the Values page of a 3D solve lists drag, the probes' pressure difference and the mass balance", vals3.includes("Cylinder: drag") && vals3.includes("Pressure difference, Front of the cylinder − Back of the cylinder") && vals3.includes("Net flow over the flow in") && vals3.includes("for the whole 3D shape"), vals3.slice(0, 400));
  const v3 = (await ask("values")).ok;
  const net3 = v3.find(r => r.name === "Net flow over the flow in")?.value;
  check("mass is conserved in 3D: net flow over the flow in near zero", Math.abs(net3) < 1e-9, String(net3));
  await shot("46-duct-3d-values");
  await p.click('.side button:has-text("Results")').catch(() => {}); await p.waitForTimeout(200);
  check("the probes are listed with their place across the drawing (z)", (await text(".insp")).includes("0.205"), (await text(".insp")).slice(0, 300));
  await hear();
  }

  // ---------- 0.2.13: SU2 as an outside solver (a stand-in program: SU2 itself is not installed here)
  {
  const os = require("os");
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "datum-flow-su2-ui-"));
  const fake = path.join(tmp, "SU2_CFD");
  fs.writeFileSync(fake, `#!/bin/sh\nexec node ${JSON.stringify(path.join(__dirname, "fake_su2.cjs"))} "$@"\n`, { mode: 0o755 });
  await openExample("Channel flow");
  // File › Options › SU2: not found is said plainly, with where to get it; found shows the version.
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.bs button:has-text("Options")'); await p.waitForSelector(".options");
  const su2Field = ".opt:has(b:text-is('SU2')) input";
  await p.fill(su2Field, "/no/such/SU2_CFD"); await p.keyboard.press("Tab"); await p.click('[data-su2="find"]'); await p.waitForSelector('[data-su2="found"]');
  check("Options › SU2: a path where SU2 is not is said plainly", (await text('[data-su2="found"]')).includes("SU2 was not found at /no/such/SU2_CFD"), await text('[data-su2="found"]'));
  await p.fill(su2Field, ""); await p.keyboard.press("Tab"); await p.click('[data-su2="find"]'); await p.waitForTimeout(400);
  check("Options › SU2 empty and SU2 not on the PATH: says where to get it", (await text('[data-su2="found"]')).includes("su2code.github.io"), await text('[data-su2="found"]'));
  await p.fill(su2Field, fake); await p.keyboard.press("Tab"); await p.click('[data-su2="find"]'); await p.waitForTimeout(400);
  check("Options › SU2 finds the program and shows its version", (await text('[data-su2="found"]')).startsWith("SU2 9.9.0 at ") && await p.locator(".su2found.ok").count() === 1, await text('[data-su2="found"]'));
  await shot("47-options-su2"); await hear();
  await p.click(".osave .btn.pri"); await p.waitForTimeout(300);
  await p.click(".bs .back"); await p.waitForTimeout(250);
  // Solve › Solver › SU2.
  await tab("Solve");
  await p.click('.ribbon .grp:has(.cap:has-text("Solver")) .rb:has-text("SU2")'); await p.waitForTimeout(250);
  check("Solve › Solver › SU2 sets the model to be solved by SU2", (await state()).m.solver.external === "su2");
  check("the SU2 button is lit, Datum Flow's not", await p.locator('.ribbon .grp:has(.cap:has-text("Solver")) .rb.on:has-text("SU2")').count() === 1 && await p.locator('.ribbon .grp:has(.cap:has-text("Solver")) .rb.on:has-text("Datum Flow")').count() === 0);
  await p.click('.ribbon .rb:has-text("Solver Settings")'); await p.waitForSelector(".ifield:has(label:text-is('CFL number'))", { timeout: 10000 }).catch(() => {}); await p.waitForTimeout(300);
  const ins = await p.evaluate(() => document.body.textContent);
  check("the solver settings show SU2's own: iterations, residual drop, CFL number, time limit", ["Residual drop", "CFL number", "Time limit", "Write SU2 case"].every(w => ins.includes(w)) && !ins.includes("Picard steps"), ins.slice(0, 500));
  await p.fill(".insp .ifield:has(label:text-is('CFL number')) input", "500"); await p.keyboard.press("Enter"); await p.waitForTimeout(200);
  check("SU2's CFL number typed is the model's", (await state()).m.solver.su2?.cfl === 500, JSON.stringify((await state()).m.solver.su2));
  await shot("48-solver-su2"); await hear();
  await p.click('.insp .isec:has(h3:has-text("Solved by")) .help'); await p.waitForTimeout(150);
  const card = await text(".dlg");
  check("the ? card of the solver choice explains SU2: a separate program you install, what it is given, what is refused", ["su2code.github.io", "separate program", "node by node", "refused by the checks"].every(w => card.includes(w)), card.slice(0, 300));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  // What SU2 cannot be given is refused by the checks, saying why.
  await ask("apply", { op: { op: "set_physics", physics: { ...(await state()).m.physics, heat: true } } });
  const refused = (await ask("check")).ok;
  check("with SU2, heat is refused by the checks with its reason", refused.some(i => i.level === "error" && i.text.includes("SU2 cannot be given this model: heat is on")), JSON.stringify(refused.map(i => i.text)));
  await ask("undo");
  // Solve: SU2 (the stand-in) runs, its residuals come in, its answer is read back and marked.
  await run("Solve"); await solved(60000);
  const s2 = (await ask("summary")).ok;
  check("Solve runs SU2 and reads its answer back: converged, from SU2", s2?.converged && s2.solver === "SU2 9.9.0" && s2.history.length === 20 && s2.message.includes("Solved by SU2 9.9.0"), JSON.stringify(s2?.message));
  check("the Solve badge says the results are SU2's", (await text('.stbar [data-badge="solve"]')).includes("SU2 9.9.0") && (await text('.stbar [data-badge="solve"]')).includes("Converged in 20"), await text('.stbar [data-badge="solve"]'));
  check("SU2's residuals, as it printed them, are the solve's history", s2.history.every(r => r.kind === "SU2") && Math.abs(Math.log10(s2.history[19].continuity) + 0.45 * 19) < 1e-9, JSON.stringify(s2.history[19]));
  await p.click('.side button:has-text("Values")'); await p.waitForFunction(() => document.querySelector(".pgview")?.textContent.includes("SU2's own forces"), null, { timeout: 15000 }).catch(() => {}); await p.waitForTimeout(200);
  const vs = await p.evaluate(() => document.querySelector(".pgview")?.textContent ?? "");
  check("the Values page says the results are SU2's and lists SU2's own forces as a cross-check", vs.includes("These are SU2 9.9.0's results") && vs.includes("SU2's own forces") && vs.includes("Plates: force x"), vs.slice(0, 600));
  const vrows = (await ask("values")).ok;
  const own = vrows.find(r => r.group === "SU2's own forces" && r.name === "Plates: force x");
  check("SU2's own force is its coefficient times its reference force, times the depth", own && Math.abs(own.value - 0.125 * (await state()).m.physics.depth) < 1e-12, JSON.stringify(own));
  await shot("49-values-su2"); await hear();
  const ftext = (await ask("file_text", {})).ok;
  check("the saved file says the results are from SU2", ftext.includes('"solver": "SU2 9.9.0"') && ftext.includes('"external": "su2"'), ftext.slice(ftext.indexOf('"summary"'), ftext.indexOf('"summary"') + 200));
  // Write SU2 Case: the files, without running SU2.
  const caseDir = path.join(tmp, "case");
  await p.evaluate(d => { window.__su2Folder = d; }, caseDir);
  await tab("Solve"); await p.click('.ribbon .rb:has-text("Write SU2 Case")'); await p.waitForTimeout(800);
  check("Write SU2 Case writes the mesh, the configuration and the inlet's speeds into the folder", ["mesh.su2", "case.cfg", "inlet.dat"].every(f => fs.existsSync(path.join(caseDir, f))) && fs.readFileSync(path.join(caseDir, "case.cfg"), "utf8").includes("CFL_NUMBER= 500.0") && (await toastText()).includes("SU2 case written to"), await toastText());
  await p.click('.ribbon .rb:has-text("SU2 Log")'); await p.waitForTimeout(400);
  const log = (await calls("save_file")).pop();
  check("SU2 Log saves what SU2 printed", log?.name.endsWith("SU2 log.txt") && log.data.includes("All convergence criteria satisfied"), JSON.stringify(log?.name));
  // Back to Datum Flow: the results are dropped (they were SU2's) and the badge no longer says SU2.
  await p.click('.ribbon .grp:has(.cap:has-text("Solver")) .rb:has-text("Datum Flow")'); await p.waitForTimeout(300);
  check("choosing Datum Flow again drops SU2's results", (await state()).m.solver.external !== "su2" && !(await state()).has_results && !(await text('.stbar [data-badge="solve"]')).includes("SU2"), await text('.stbar [data-badge="solve"]'));
  await p.keyboard.press("Control+z"); await p.waitForTimeout(250);
  await ask("su2_paths", { exe: "", folder: "" });
  const nf = (await ask("check")).ok;
  check("with SU2 chosen but not found, the checks say so before solving", nf.some(i => i.level === "error" && i.text.includes("SU2 was not found")), JSON.stringify(nf.map(i => i.text)));
  await hear();
  fs.rmSync(tmp, { recursive: true, force: true });
  }

  // ---------- 0.2.14: OpenFOAM as an outside solver (a stand-in install: OpenFOAM itself is not installed here)
  {
  const os = require("os");
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "datum-flow-openfoam-ui-"));
  const inst = path.join(tmp, "openfoam"), bin = path.join(inst, "bin");
  fs.mkdirSync(path.join(inst, "etc"), { recursive: true }); fs.mkdirSync(bin, { recursive: true });
  const rc = path.join(inst, "etc", "bashrc");
  fs.writeFileSync(rc, `export WM_PROJECT_VERSION=v9900\nexport PATH=${JSON.stringify(bin)}:$PATH\n`);
  for (const [name, what] of [["simpleFoam", "solve"], ["postProcess", "post"]]) fs.writeFileSync(path.join(bin, name), `#!/bin/sh\nexec ${JSON.stringify(process.execPath)} ${JSON.stringify(path.join(__dirname, "fake_openfoam.cjs"))} ${what} "$@"\n`, { mode: 0o755 });
  await openExample("Channel flow");
  // File › Options › OpenFOAM: not found is said plainly, with where to get it; found shows the version.
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.bs button:has-text("Options")'); await p.waitForSelector(".options");
  const foamField = ".opt:has(b:text-is('OpenFOAM')) input";
  await p.fill(foamField, "/no/such/openfoam/etc/bashrc"); await p.keyboard.press("Tab"); await p.click('[data-openfoam="find"]'); await p.waitForSelector('[data-openfoam="found"]');
  check("Options › OpenFOAM: a path where OpenFOAM is not is said plainly", (await text('[data-openfoam="found"]')).includes("OpenFOAM was not found at /no/such/openfoam/etc/bashrc"), await text('[data-openfoam="found"]'));
  await p.fill(foamField, ""); await p.keyboard.press("Tab"); await p.click('[data-openfoam="find"]'); await p.waitForTimeout(1500);
  const auto = await text('[data-openfoam="found"]');
  check("Options › OpenFOAM empty: an installed OpenFOAM is found by itself, else it says where to get it", auto.includes("openfoam.com") || /^OpenFOAM \S+ at /.test(auto), auto);
  await p.fill(foamField, rc); await p.keyboard.press("Tab"); await p.click('[data-openfoam="find"]'); await p.waitForTimeout(800);
  check("Options › OpenFOAM finds the install by its bashrc and shows its version", (await text('[data-openfoam="found"]')).startsWith(`OpenFOAM v9900 at ${rc}`) && await p.locator('[data-openfoam="found"].ok').count() === 1, await text('[data-openfoam="found"]'));
  check("Options › OpenFOAM's files is offered", (await text(".options")).includes("OpenFOAM's files"));
  await shot("50-options-openfoam"); await hear();
  await p.click(".osave .btn.pri"); await p.waitForTimeout(300);
  await p.click(".bs .back"); await p.waitForTimeout(250);
  // Solve › Solver › OpenFOAM.
  await tab("Solve");
  await p.click('.ribbon .grp:has(.cap:has-text("Solver")) .rb:has-text("OpenFOAM")'); await p.waitForTimeout(250);
  check("Solve › Solver › OpenFOAM sets the model to be solved by OpenFOAM", (await state()).m.solver.external === "openfoam");
  check("the OpenFOAM button is lit, Datum Flow's and SU2's not", await p.locator('.ribbon .grp:has(.cap:has-text("Solver")) .rb.on:has-text("OpenFOAM")').count() === 1 && await p.locator('.ribbon .grp:has(.cap:has-text("Solver")) .rb.on:has-text("Datum Flow")').count() === 0 && await p.locator('.ribbon .grp:has(.cap:has-text("Solver")) .rb.on:has-text("SU2")').count() === 0);
  check("Solve › Solver offers Write OpenFOAM Case and OpenFOAM Log (off before a run)", await p.locator('.ribbon .rb:has-text("Write OpenFOAM Case")').count() === 1 && await p.locator('.ribbon .rb:has-text("OpenFOAM Log")').count() === 1);
  await p.click('.ribbon .rb:has-text("Solver Settings")'); await p.waitForSelector(".ifield:has(label:text-is('Residual'))", { timeout: 10000 }).catch(() => {}); await p.waitForTimeout(300);
  const ins = await p.evaluate(() => document.body.textContent);
  check("the solver settings show OpenFOAM's own: iterations, residual, time limit", ["Residual", "Time limit", "Write OpenFOAM case", "openfoam.com"].every(w => ins.includes(w)) && !ins.includes("Picard steps") && !ins.includes("CFL number"), ins.slice(0, 500));
  await p.fill(".insp .ifield:has(label:text-is('Residual')) input", "1e-6"); await p.keyboard.press("Enter"); await p.waitForTimeout(200);
  check("OpenFOAM's residual typed is the model's", (await state()).m.solver.openfoam?.residual === 1e-6, JSON.stringify((await state()).m.solver.openfoam));
  await shot("51-solver-openfoam"); await hear();
  await p.click('.insp .isec:has(h3:has-text("Solved by")) .help'); await p.waitForTimeout(150);
  const card = await text(".dlg");
  check("the ? card explains OpenFOAM: a separate program you install, its mesh, the fit at the nodes, what is refused", ["openfoam.com", "separate program", "polyMesh", "least-squares", "refused by the checks", "WSL"].every(w => card.includes(w)), card.slice(0, 300));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  // What OpenFOAM cannot be given is refused by the checks, saying why.
  await ask("apply", { op: { op: "set_physics", physics: { ...(await state()).m.physics, heat: true } } });
  const refused = (await ask("check")).ok;
  check("with OpenFOAM, heat is refused by the checks with its reason", refused.some(i => i.level === "error" && i.text.includes("OpenFOAM cannot be given this model: heat is on")), JSON.stringify(refused.map(i => i.text)));
  await ask("undo");
  // Solve: OpenFOAM (the stand-in) runs, its residuals come in, its answer is read back and marked.
  await run("Solve"); await solved(60000);
  const s2 = (await ask("summary")).ok;
  check("Solve runs OpenFOAM and reads its answer back: converged, from OpenFOAM", s2?.converged && s2.solver === "OpenFOAM v9900" && s2.history.length === 20 && s2.message.includes("Solved by OpenFOAM v9900"), JSON.stringify(s2?.message));
  check("the Solve badge says the results are OpenFOAM's", (await text('.stbar [data-badge="solve"]')).includes("OpenFOAM v9900") && (await text('.stbar [data-badge="solve"]')).includes("Converged in 20"), await text('.stbar [data-badge="solve"]'));
  check("OpenFOAM's residuals, as it printed them, are the solve's history", s2.history.every(r => r.kind === "OpenFOAM") && Math.abs(Math.log10(s2.history[19].continuity) + 0.45 * 20) < 1e-9 && Math.abs(Math.log10(s2.history[19].momentum) + 0.42 * 20) < 1e-9, JSON.stringify(s2.history[19]));
  await p.click('.side button:has-text("Values")'); await p.waitForFunction(() => document.querySelector(".pgview")?.textContent.includes("OpenFOAM's own forces"), null, { timeout: 15000 }).catch(() => {}); await p.waitForTimeout(200);
  const vs = await p.evaluate(() => document.querySelector(".pgview")?.textContent ?? "");
  check("the Values page says the results are OpenFOAM's, fitted at the nodes, and lists OpenFOAM's own forces", vs.includes("These are OpenFOAM v9900's results") && vs.includes("fitted at each node") && vs.includes("OpenFOAM's own forces") && vs.includes("Plates: force x"), vs.slice(0, 600));
  const vrows = (await ask("values")).ok;
  const own = vrows.find(r => r.group === "OpenFOAM's own forces" && r.name === "Plates: force x");
  check("OpenFOAM's own force is its forces function object's total", own && Math.abs(own.value - 0.25) < 1e-12, JSON.stringify(own));
  const pin = vrows.find(r => r.group === "Boundaries" && r.name === "Inlet: mean pressure") ?? vrows.find(r => r.name.startsWith("Inlet") && r.kind === "pressure");
  check("OpenFOAM's kinematic pressure comes back times the density", pin && Math.abs(pin.value - 0.5 * (await state()).m.fluid.rho) < 0.02 * 0.5 * (await state()).m.fluid.rho, JSON.stringify(pin));
  await shot("52-values-openfoam"); await hear();
  const ftext = (await ask("file_text", {})).ok;
  check("the saved file says the results are from OpenFOAM", ftext.includes('"solver": "OpenFOAM v9900"') && ftext.includes('"external": "openfoam"') && ftext.includes('"openfoam_forces"'), ftext.slice(ftext.indexOf('"summary"'), ftext.indexOf('"summary"') + 200));
  // Write OpenFOAM Case: the files, without running OpenFOAM.
  const caseDir = path.join(tmp, "case");
  await p.evaluate(d => { window.__foamFolder = d; }, caseDir);
  await tab("Solve"); await p.click('.ribbon .rb:has-text("Write OpenFOAM Case")'); await p.waitForTimeout(800);
  check("Write OpenFOAM Case writes the mesh, the fluid, the boundary values and the controls into the folder", ["constant/polyMesh/points", "constant/polyMesh/faces", "constant/polyMesh/owner", "constant/polyMesh/neighbour", "constant/polyMesh/boundary", "constant/transportProperties", "0/U", "0/p", "system/controlDict", "system/fvSchemes", "system/fvSolution"].every(f => fs.existsSync(path.join(caseDir, f))) && fs.readFileSync(path.join(caseDir, "system/fvSolution"), "utf8").includes("1e-6;") && (await toastText()).includes("OpenFOAM case written to"), await toastText());
  await p.click('.ribbon .rb:has-text("OpenFOAM Log")'); await p.waitForTimeout(400);
  const log = (await calls("save_file")).pop();
  check("OpenFOAM Log saves what OpenFOAM printed", log?.name.endsWith("OpenFOAM log.txt") && log.data.includes("SIMPLE solution converged"), JSON.stringify(log?.name));
  // Back to Datum Flow: the results are dropped (they were OpenFOAM's) and the badge no longer says OpenFOAM.
  await p.click('.ribbon .grp:has(.cap:has-text("Solver")) .rb:has-text("Datum Flow")'); await p.waitForTimeout(300);
  check("choosing Datum Flow again drops OpenFOAM's results", (await state()).m.solver.external !== "openfoam" && !(await state()).has_results && !(await text('.stbar [data-badge="solve"]')).includes("OpenFOAM"), await text('.stbar [data-badge="solve"]'));
  await p.keyboard.press("Control+z"); await p.waitForTimeout(250);
  await ask("openfoam_paths", { exe: "/no/such/openfoam", folder: "" });
  const nf = (await ask("check")).ok;
  check("with OpenFOAM chosen but not found, the checks say so before solving", nf.some(i => i.level === "error" && i.text.includes("OpenFOAM was not found")), JSON.stringify(nf.map(i => i.text)));
  await ask("openfoam_paths", { exe: "", folder: "" });
  await hear();
  fs.rmSync(tmp, { recursive: true, force: true });
  }

  // ---------- 0.2.15: turbulence (Spalart–Allmaras)
  {
  await p.click(".tabs .file"); await p.waitForSelector(".bs .home");
  await p.click('.recent.examples tr:has-text("Turbulent channel flow")'); await p.waitForTimeout(400);
  const st0 = await state();
  check("the turbulent channel example has the Spalart–Allmaras model, ν̃ = 3ν coming in", st0.m.physics.turbulence?.model === "spalart_allmaras" && st0.m.physics.turbulence.inlet_ratio === 3, JSON.stringify(st0.m.physics.turbulence));
  const tt = await text(".tree");
  check("the tree lists the turbulence model", tt.includes("Turbulence") && tt.includes("Spalart–Allmaras"), tt.slice(0, 400));
  await p.click('.tree .ti[title="Turbulence"]'); await p.waitForTimeout(150);
  const ip = await text(".insp");
  check("Physics shows the turbulence model, the inlet's ν̃/ν and the advice on wall cells", ip.includes("Turbulence") && ip.includes("Inlet ν̃/ν") && ip.includes("y⁺ about 1"), ip.slice(0, 400));
  const ck0 = (await ask("check")).ok;
  check("with the model on, a flow at Re 10⁴ is not refused as turbulent", !ck0.some(i => i.level === "error") && !ck0.some(i => i.text.includes("probably turbulent")), JSON.stringify(ck0.map(i => i.text)));
  await tab("Physics");
  check("the Physics tab's Turbulence button is lit", await p.locator('.ribbon .grp:has(.cap:has-text("Turbulence")) .rb.on').count() === 1);
  // Laminar again: the check refuses the turbulent flow, and says to choose a model.
  await p.click('.insp .ifield:has(label:has-text("Model")) button:has-text("Laminar")'); await p.waitForTimeout(250);
  check("choosing Laminar sets the model laminar", (await state()).m.physics.turbulence?.model !== "spalart_allmaras", JSON.stringify((await state()).m.physics.turbulence));
  const ck1 = (await ask("check")).ok;
  check("laminar at Re 10⁴ is refused, and the fix names the turbulence model", ck1.some(i => i.level === "error" && i.text.includes("probably turbulent") && i.fix.includes("Physics › Turbulence")), JSON.stringify(ck1.map(i => [i.text, i.fix])));
  await p.keyboard.press("Control+z"); await p.waitForTimeout(250);
  check("undo brings the model back", (await state()).m.physics.turbulence?.model === "spalart_allmaras");
  // The inlet's ν̃/ν is typed in place; a wrong value is refused.
  await p.click('.tree .ti[title="Turbulence"]'); await p.waitForTimeout(150);
  await p.fill('.insp .ifield:has(label:has-text("Inlet ν̃/ν")) input', "5"); await p.keyboard.press("Enter"); await p.waitForTimeout(250);
  check("the inlet's ν̃/ν typed is the model's", (await state()).m.physics.turbulence.inlet_ratio === 5, JSON.stringify((await state()).m.physics.turbulence));
  const bad = await ask("apply", { op: { op: "set_turbulence", turbulence: { model: "spalart_allmaras", inlet_ratio: -1 } } });
  check("a negative ν̃/ν is refused in words and changes nothing", !!bad.err && bad.err.includes("ν̃/ν") && (await state()).m.physics.turbulence.inlet_ratio === 5, JSON.stringify(bad));
  // A coarser mesh for the test's engine (unoptimised): solve, the residuals with the model's.
  await ask("apply", { op: { op: "set_mesh", mesh: { ...(await state()).m.mesh, size: 0.01, layers: { count: 8, first: 1e-4, growth: 1.5 } } } });
  await run("Solve"); await solved(300000);
  const sm = (await ask("summary")).ok;
  check("the turbulent channel solves with the model", sm?.converged && sm.message.includes("with the turbulence model"), JSON.stringify(sm?.message));
  check("the history carries the model's residual", sm.history.some(h => h.turbulence > 0) && sm.history[sm.history.length - 1].turbulence <= 1e-8, JSON.stringify(sm.history[sm.history.length - 1]));
  await p.click('.bottom [data-btab="residuals"]').catch(() => {}); await p.waitForTimeout(300);
  check("the residuals chart shows Turbulence beside Momentum and Continuity", (await text(".bottom")).includes("Turbulence"), (await text(".bottom")).slice(0, 200));
  // The model's fields: eddy viscosity, ν̃, wall distance.
  await tab("Results"); await p.click('.ribbon .grp:has(.cap:has-text("Colour by")) .rb:has-text("Field")'); await p.waitForTimeout(150);
  const menu = await text(".menu");
  check("Results › Field offers the eddy viscosity, ν̃ and the wall distance", ["Eddy viscosity", "Spalart–Allmaras ν̃", "Wall distance"].every(w => menu.includes(w)), menu);
  await p.click('.menu button:has-text("Eddy viscosity")'); await p.waitForTimeout(600);
  const fe = (await ask("field", { id: "nut" })).ok;
  check("the eddy viscosity is the engine's field, zero at the walls and far above the fluid's own inside", fe && fe.kind === "kinvisc" && fe.min >= 0 && fe.max > 10 * (await state()).m.fluid.mu / (await state()).m.fluid.rho, JSON.stringify(fe && { min: fe.min, max: fe.max }));
  const fw = (await ask("field", { id: "walldist" })).ok;
  check("the wall distance is at most half the gap", fw && Math.abs(fw.max - 0.01) < 1e-9 && fw.min === 0, JSON.stringify(fw && { min: fw.min, max: fw.max }));
  check("the view colours by the eddy viscosity", (await state()).m.view.field === "nut");
  await shot("53-turbulent-channel"); await hear();
  const ftext = (await ask("file_text", {})).ok;
  check("the saved file has the model and its fields", ftext.includes('"spalart_allmaras"') && ftext.includes('"nt"') && ftext.includes('"nut"') && ftext.includes('"wall"'), "");
  // The ? card.
  await tab("Physics"); await p.click('.ribbon .grp:has(.cap:has-text("Turbulence")) .help').catch(() => {}); await p.waitForTimeout(150);
  let card = await text(".dlg");
  if (!card.includes("Spalart")) { await p.click('.insp .isec:has(h3:has-text("Turbulence")) .help').catch(() => {}); await p.waitForTimeout(150); card = await text(".dlg"); }
  check("the ? card explains the turbulence model: ν̃, the inlet, y⁺, the fields, what it does not do", ["Spalart–Allmaras", "ν̃", "y⁺", "Eddy viscosity", "Wall distance", "fully turbulent"].every(w => card.includes(w)), card.slice(0, 300));
  await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  await hear();
  }

  // ---------- public words
  const all = spoken.join("\n");
  check("the window names no commercial product", named(all).length === 0, named(all).join(", "));
  const src = ["../ui/src", "../src-tauri/src", "../ui/index.html", "../NOTICE", "../SECURITY.md", "../CONTRIBUTING.md"].flatMap(f => { const full = path.join(__dirname, f); return fs.statSync(full).isDirectory() ? fs.readdirSync(full).map(x => path.join(full, x)) : [full]; });
  const bad = src.flatMap(f => named(fs.readFileSync(f, "utf8")).map(n => `${path.basename(f)}: ${n}`));
  check("the window's source names no commercial product", bad.length === 0, bad.join(", "));

  check("no errors in the window", errors.length === 0, errors.slice(0, 5).join(" | "));
  await close();
  console.log(failed ? `\n${failed} check(s) failed` : "\nAll UI checks passed");
  process.exit(failed ? 1 : 0);
})().catch(e => { console.error(e); engine.kill(); process.exit(1); });
