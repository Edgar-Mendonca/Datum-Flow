// A stand-in for SU2's SU2_CFD in the window's tests (SU2 itself is not installed there). It is
// run by a two-line wrapper the tests write, as Datum Flow runs SU2: in the case's folder with
// case.cfg. It reads the mesh's points, prints residual lines as SU2 does, and writes an answer
// (fluid at rest, a falling pressure) and a history with a force on every wall, so the runner,
// the residual plot, the reading back and the window's marks of "from SU2" can be checked.
const fs = require("fs");
const arg = process.argv[2] ?? "";
if (arg === "--help") { console.log('SU2 v9.9.0 "Stand-in", a test stand-in for the window checks'); process.exit(0); }
const cfg = fs.readFileSync(arg, "utf8");
if (!cfg.includes("SOLVER= INC_NAVIER_STOKES")) { console.log("Error in the stand-in: not an incompressible case."); process.exit(3); }
const mesh = fs.readFileSync("mesh.su2", "utf8").split("\n");
const at = mesh.findIndex(l => l.startsWith("NPOIN="));
const n = +mesh[at].split("=")[1];
const pts = mesh.slice(at + 1, at + 1 + n).map(l => l.trim().split(/\s+/).map(Number));
const xmax = Math.max(...pts.map(q => q[0]));
const walls = (cfg.match(/^MARKER_HEATFLUX= \( (.*) \)$/m)?.[1] ?? "").split(",").map(s => s.trim()).filter((_, i) => i % 2 === 0);
console.log("|  Inner_Iter|   relrms[P]|   relrms[U]|   relrms[V]|");
for (let i = 0; i < 20; i++) console.log(`|${String(i).padStart(12)}|${(-0.45 * i).toFixed(6).padStart(12)}|${(-0.5 * i).toFixed(6).padStart(12)}|${(-0.42 * i).toFixed(6).padStart(12)}|`);
fs.writeFileSync("restart_flow.csv", '"PointID","x","y","Pressure","Velocity_x","Velocity_y"\n' + pts.map((q, i) => `${i}, ${q[0].toExponential(15)}, ${q[1].toExponential(15)}, ${(0.5 * (1 - q[0] / xmax)).toExponential(15)}, 0.0, 0.0`).join("\n") + "\n");
fs.writeFileSync("history.csv", ['"Inner_Iter","relrms[P]","RefForce"', ...walls.flatMap(w => [`"CFx(${w})"`, `"CFy(${w})"`])].join(",") + "\n" + ["19", "-8.5", "0.5", ...walls.flatMap(() => ["0.25", "0.0"])].join(", ") + "\n");
console.log("All convergence criteria satisfied.");
