// A stand-in for OpenFOAM's programs in the window's tests (OpenFOAM itself is not installed
// there). The tests write a small install: an etc/bashrc that puts two wrappers on the PATH,
// simpleFoam and postProcess, which run this script as "solve" or "post", in the case's folder, as
// Datum Flow runs OpenFOAM. "solve" reads the mesh's cells, prints residual lines as OpenFOAM's
// steady solver does and writes an answer (fluid at rest, a falling pressure, one value per cell);
// "post" writes a force on every wall, so the runner, the residual plot, the reading back and the
// window's marks of "from OpenFOAM" can be checked.
const fs = require("fs");
const [what, arg] = process.argv.slice(2);
if (arg === "-help") { console.log("Usage: simpleFoam [OPTIONS]\nA test stand-in for the window checks"); process.exit(0); }
if (what === "post") {
  const dict = fs.readFileSync("system/controlDict.forces", "utf8");
  for (const w of new Set(dict.match(/forces_[A-Za-z0-9_]+/g) ?? [])) {
    fs.mkdirSync(`postProcessing/${w}/20`, { recursive: true });
    fs.writeFileSync(`postProcessing/${w}/20/force.dat`, "# Time total_x total_y total_z\n20 0.25 0 0\n");
  }
  console.log("End");
  process.exit(0);
}
if (!fs.readFileSync("constant/turbulenceProperties", "utf8").includes("simulationType  laminar;")) { console.log("--> FOAM FATAL ERROR: the stand-in expects a laminar case"); process.exit(3); }
const list = name => { const t = fs.readFileSync(`constant/polyMesh/${name}`, "utf8"); const b = t.slice(t.indexOf("}\n") + 2).trim().split("\n"); const n = +b[0]; return b.slice(2, 2 + n); };
const pts = list("points").map(l => l.replace(/[()]/g, "").trim().split(/\s+/).map(Number));
const faces = list("faces"), owner = list("owner").map(Number);
const nCells = Math.max(...owner) + 1;
const xs = new Array(nCells).fill(0);
// The front faces (triangles, z above 0) give each cell's centre.
faces.forEach((f, i) => { const v = f.slice(2, -1).split(" ").map(Number); if (v.length === 3 && pts[v[0]][2] > 0) xs[owner[i]] = (pts[v[0]][0] + pts[v[1]][0] + pts[v[2]][0]) / 3; });
const xmax = Math.max(...pts.map(q => q[0]));
for (let i = 1; i <= 20; i++) {
  console.log(`Time = ${i}\n\nsmoothSolver:  Solving for Ux, Initial residual = ${Math.pow(10, -0.5 * i)}, Final residual = 0, No Iterations 2`);
  console.log(`smoothSolver:  Solving for Uy, Initial residual = ${Math.pow(10, -0.42 * i)}, Final residual = 0, No Iterations 2`);
  console.log(`GAMG:  Solving for p, Initial residual = ${Math.pow(10, -0.45 * i)}, Final residual = 0, No Iterations 5\nExecutionTime = 0.01 s  ClockTime = 0 s\n`);
}
fs.mkdirSync("20", { recursive: true });
fs.writeFileSync("20/U", `FoamFile\n{\n    object      U;\n}\ninternalField   uniform (0 0 0);\n`);
fs.writeFileSync("20/p", `FoamFile\n{\n    object      p;\n}\ninternalField   nonuniform List<scalar>\n${nCells}\n(\n${xs.map(x => (0.5 * (1 - x / xmax)).toExponential(15)).join("\n")}\n)\n;\n`);
console.log("\nSIMPLE solution converged in 20 iterations\n\nEnd");
