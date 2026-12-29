//! Templates and examples: complete models, ready to mesh and solve. The benchmark cases use a
//! plain "benchmark fluid" so their Reynolds or Rayleigh number is exact.

use crate::fluid;
use crate::model::*;

/// (id, title, one line) of every example, in menu order.
pub const EXAMPLES: [(&str, &str, &str); 23] = [
    ("tutorial", "Tutorial: a warm rod in a water channel", "The guided example: every view used, with a note on each saying how it was filled in."),
    ("cavity-100", "Lid-driven cavity, Re 100", "A square box whose lid slides: one large eddy."),
    ("cavity-1000", "Lid-driven cavity, Re 1000", "The same box at ten times the speed: corner eddies appear."),
    ("cavity-start", "Cavity started from rest (in time)", "The Re 100 box followed in time as its lid starts: the eddy forms and settles."),
    ("cavity-thinning", "Cavity, shear-thinning fluid", "The lid-driven box with a power-law fluid, n = 0.5: the eddy moves towards the lid."),
    ("channel", "Channel flow", "Water between two plates: the exact parabolic profile and pressure drop."),
    ("channel-turbulent", "Turbulent channel flow", "Water between two plates at Re 10⁴ with the Spalart–Allmaras model: thin layers at the walls, the eddy viscosity and the flatter turbulent profile."),
    ("cylinder", "Flow past a cylinder, Re 20", "The standard benchmark: drag, lift and pressure difference."),
    ("cylinder-100", "Vortex shedding behind a cylinder, Re 100", "The benchmark cylinder five times faster, followed in time: vortices shed from alternate sides."),
    ("duct-3d", "Cylinder in a square duct, Re 20 (3D)", "The 3D benchmark: the cylinder channel extruded into a square duct, meshed in 27-node bricks and solved in 3D: drag, lift and pressure difference."),
    ("step", "Backward-facing step", "Air over a step: how far the recirculation reaches."),
    ("pipe-expansion", "Pipe with a sudden expansion", "A round pipe that doubles in diameter, solved as axisymmetric: the ring eddy past the step."),
    ("cylinder-row", "Row of cylinders, one section", "A repeating section of an endless row: periodic ends, slip lines between the rows."),
    ("heated-1e3", "Heated cavity, Ra 10³", "Natural convection between a warm and a cool wall: almost pure conduction."),
    ("heated-1e4", "Heated cavity, Ra 10⁴", "Natural convection: one roll, Nusselt number 2.24."),
    ("heated-1e5", "Heated cavity, Ra 10⁵", "Natural convection: boundary layers form on the walls."),
    ("heated-1e6", "Heated cavity, Ra 10⁶", "Natural convection: thin boundary layers and a layered core."),
    ("heated-warming", "Heated cavity warming up (in time)", "The Ra 10⁵ box starting cold, followed in time: the warm wall heats it and the roll forms."),
    ("conducting-wall", "Cavity with a conducting wall", "Natural convection in a box warmed through a conducting wall: heat crosses the wall, then the air carries it."),
    ("fin-in-air", "Aluminium fin in an air stream", "A warm base plate with one fin standing in a channel of air: heat conducts up the fin and the air carries it away."),
    ("heatsink-row", "Heat sink with five fins", "A warm base with a row of five aluminium fins across a channel of air: how much heat each fin gives, and how well it carries it."),
    ("heatsink", "Heat-sink fin channel", "Air between two warm fins: pressure drop and heat removed."),
    ("empty", "Empty model", "A blank drawing."),
];

/// The folders of File › Examples, in order.
pub const FOLDERS: [&str; 3] = ["Flow in channels", "Closed boxes", "Heat"];

/// The folder an example belongs to ("" for the empty model).
pub fn folder(id: &str) -> &'static str {
    match id {
        "tutorial" | "channel" | "channel-turbulent" | "cylinder" | "cylinder-100" | "duct-3d" | "step" | "cylinder-row" | "pipe-expansion" => FOLDERS[0],
        "cavity-100" | "cavity-1000" | "cavity-start" | "cavity-thinning" => FOLDERS[1],
        "heated-1e3" | "heated-1e4" | "heated-1e5" | "heated-1e6" | "heated-warming" | "conducting-wall" | "fin-in-air" | "heatsink-row" | "heatsink" => FOLDERS[2],
        _ => "",
    }
}

/// The templates of the Geometry tab: (id, title).
pub const TEMPLATES: [(&str, &str); 5] = [("channel", "Channel"), ("cavity-100", "Cavity"), ("step", "Step"), ("cylinder", "Cylinder in a channel"), ("heated-1e4", "Heated box")];

fn rect(id: u32, name: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> Shape {
    Shape { id, name: name.into(), hole: false, geom: Geom::rect(x0, y0, x1, y1), edges: vec!["Bottom".into(), "Right".into(), "Top".into(), "Left".into()], solid: None }
}
fn bc(id: u32, name: &str, shape: u32, edges: &[u32], kind: BcKind, heat: HeatBc) -> Boundary {
    Boundary { id, name: name.into(), edges: edges.iter().map(|e| EdgeRef { shape, edge: *e }).collect(), kind, heat }
}
fn wall() -> BcKind { BcKind::Wall { u: [0.0; 2] } }
fn mon(name: &str, kind: MonitorKind) -> Monitor { Monitor { name: name.into(), kind } }

/// A square cavity of side 1 m whose top wall moves at 1 m/s; the fluid sets the Reynolds number.
pub fn cavity(re: f64) -> Model {
    Model {
        name: format!("Lid-driven cavity, Re {re:.0}"),
        notes: "A closed square box; the lid slides to the right at 1 m/s and drags the fluid round. Look at the streamlines: one main eddy, and small ones in the bottom corners as the Reynolds number rises.".into(),
        grid: 0.05,
        shapes: vec![rect(1, "Cavity", 0.0, 0.0, 1.0, 1.0)],
        fluid: Fluid { name: format!("Benchmark fluid (Re {re:.0})"), source: "Chosen so the Reynolds number is exact: density 1, viscosity 1/Re.".into(), ..fluid::custom("", 1.0, 1.0 / re, 1.0, 1.0, 0.0) },
        boundaries: vec![bc(2, "Lid", 1, &[2], BcKind::Wall { u: [1.0, 0.0] }, HeatBc::Insulated), bc(3, "Walls", 1, &[0, 1, 3], wall(), HeatBc::Insulated)],
        mesh: MeshSettings { size: if re > 500.0 { 0.025 } else { 0.04 }, wall: 0.5, ..Default::default() },
        monitors: vec![mon("Speed at the centre", MonitorKind::Speed { x: 0.5, y: 0.5 })],
        lines: vec![Line { name: "Vertical centre line".into(), a: [0.5, 0.0], b: [0.5, 1.0], n: 101 }, Line { name: "Horizontal centre line".into(), a: [0.0, 0.5], b: [1.0, 0.5], n: 101 }],
        ..Default::default()
    }
}

/// Water between two plates 10 mm apart and 100 mm long, mean speed 0.05 m/s (Re 500).
pub fn channel() -> Model {
    Model {
        name: "Channel flow".into(),
        notes: "Water flows between two flat plates with a fully developed (parabolic) profile. The exact answer is known: the profile stays parabolic and the pressure falls by 12 μ U L / H².".into(),
        grid: 0.005,
        shapes: vec![rect(1, "Channel", 0.0, 0.0, 0.1, 0.01)],
        fluid: fluid::preset("water", 293.15).expect("water"),
        boundaries: vec![
            bc(2, "Inlet", 1, &[3], BcKind::inlet(0.05, Profile::Parabolic), HeatBc::Insulated),
            bc(3, "Outlet", 1, &[1], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
            bc(4, "Plates", 1, &[0, 2], wall(), HeatBc::Insulated),
        ],
        mesh: MeshSettings { size: 0.002, wall: 1.0, ..Default::default() },
        monitors: vec![mon("Pressure drop", MonitorKind::PressureDrop { from: 2, to: 3 }), mon("Flow rate out", MonitorKind::FlowRate { boundary: 3 })],
        lines: vec![Line { name: "Across the channel".into(), a: [0.05, 0.0], b: [0.05, 0.01], n: 51 }],
        ..Default::default()
    }
}

/// Turbulent flow between two plates (0.2.15): water at 0.5 m/s in a 20 mm gap, Re 10⁴ on the
/// gap, with the Spalart–Allmaras model and boundary layers fine enough for y⁺ about 1.
pub fn channel_turbulent() -> Model {
    let mut m = channel();
    m.name = "Turbulent channel flow".into();
    m.notes = "Water between two plates 20 mm apart at a mean 0.5 m/s: Re about 10⁴, well above the laminar range, solved with the Spalart–Allmaras turbulence model (Physics › Turbulence). The inflow is uniform with ν̃ = 3ν; the boundary layers grow from both walls and meet. Thin layers of elements at the walls (Mesh › Boundary layers, the first 40 µm) put the first nodes at y⁺ below 1. Compare the profile across the outlet end with the Channel flow example's parabola: turbulent mixing (the eddy viscosity, Results › Field › Eddy viscosity) makes it much flatter, and the pressure drop much larger.".into();
    m.shapes = vec![rect(1, "Channel", 0.0, 0.0, 0.4, 0.02)];
    m.boundaries[0].kind = BcKind::inlet(0.5, Profile::Uniform);
    m.physics.turbulence = Turbulence { model: TurbModel::SpalartAllmaras, inlet_ratio: 3.0 };
    m.mesh = MeshSettings { size: 0.004, wall: 1.0, layers: Layers { count: 14, first: 4e-5, growth: 1.3 }, ..Default::default() };
    m.lines = vec![Line { name: "Across the channel".into(), a: [0.38, 0.0], b: [0.38, 0.02], n: 81 }];
    m
}

/// The benchmark of Schäfer & Turek (1996), case 2D-1: a cylinder slightly off the centre line of
/// a channel, Reynolds number 20 on the cylinder diameter and the mean inlet speed.
pub fn cylinder() -> Model {
    Model {
        name: "Flow past a cylinder, Re 20".into(),
        notes: "The standard benchmark of Schäfer & Turek (1996), case 2D-1. A cylinder of diameter 0.1 m sits slightly below the centre line of a channel, so there is a small lift. Published values: drag coefficient 5.5795, lift coefficient 0.010619, pressure difference front to back 0.11752 Pa. Coefficients are the force × 500 here (2 F / ρ U² D with U = 0.2 m/s).".into(),
        grid: 0.05,
        shapes: vec![
            rect(1, "Channel", 0.0, 0.0, 2.2, 0.41),
            Shape { id: 2, name: "Cylinder".into(), hole: true, geom: Geom::Circle { c: [0.2, 0.2], r: 0.05 }, edges: vec!["Cylinder".into()], solid: None },
        ],
        fluid: Fluid { name: "Benchmark fluid (ν = 0.001 m²/s)".into(), source: "Schäfer & Turek (1996): density 1 kg/m³, kinematic viscosity 0.001 m²/s.".into(), ..fluid::custom("", 1.0, 0.001, 1.0, 1.0, 0.0) },
        physics: Physics { length: 0.1, ..Default::default() },
        boundaries: vec![
            bc(3, "Inlet", 1, &[3], BcKind::inlet(0.2, Profile::Parabolic), HeatBc::Insulated),
            bc(4, "Outlet", 1, &[1], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
            bc(5, "Channel walls", 1, &[0, 2], wall(), HeatBc::Insulated),
            bc(6, "Cylinder", 2, &[0], wall(), HeatBc::Insulated),
        ],
        mesh: MeshSettings { size: 0.03, wall: 0.6, wake: 0.5, refine: vec![Refine { at: Target::Edge { shape: 2, edge: 0 }, size: 0.004 }], ..Default::default() },
        monitors: vec![mon("Drag on the cylinder", MonitorKind::Drag { boundary: 6 }), mon("Lift on the cylinder", MonitorKind::Lift { boundary: 6 })],
        probes: vec![Probe { name: "Front of the cylinder".into(), x: 0.15, y: 0.2, z: 0.0 }, Probe { name: "Back of the cylinder".into(), x: 0.25, y: 0.2, z: 0.0 }],
        lines: vec![Line { name: "Wake centre line".into(), a: [0.25, 0.2], b: [2.2, 0.2], n: 201 }],
        ..Default::default()
    }
}

/// Schäfer & Turek's case 2D-2: the cylinder in a channel at Re 100 (mean inlet speed 1 m/s),
/// followed in time from rest until the vortex street is fully developed.
pub fn cylinder_shedding() -> Model {
    let mut m = cylinder();
    m.name = "Vortex shedding behind a cylinder, Re 100".into();
    m.notes = "The benchmark of Schäfer & Turek (1996), case 2D-2: the cylinder of the Re 20 example with the inlet five times faster (mean 1 m/s, Re 100), followed in time from rest. The wake soon starts to swing and vortices leave the cylinder from alternate sides, about three times a second. Solve, then open Solve › Monitors: the lift swings between about −1 and +1 (coefficients are the force × 20 here, 2 F / (ρ U² D) with U = 1 m/s), and the drag swings twice as fast. Values › Oscillation gives the period, the extremes and the Strouhal number (published interval 0.295 to 0.305). The inlet rises to its full speed over the first half second (Time › Ramp). The longest step is held at 0.01 s, a thirtieth of the period: longer steps would damp the swinging before it could grow. It takes a few minutes.".into();
    m.boundaries[0].kind = BcKind::inlet(1.0, Profile::Parabolic);
    m.solver.time = TimeSettings { on: true, end: 8.0, max_step: 0.01, ramp: 0.5, ..Default::default() };
    m.probes.push(Probe { name: "In the wake".into(), x: 0.5, y: 0.2, z: 0.0 });
    m
}

/// Kaminski & Prakash (1986): a square cavity of air heated through a solid wall on its right
/// (thickness 0.2 L, conductivity 5 times the air's: C = 25), Gr 10⁵.
pub fn conducting_wall() -> Model {
    let t0 = 293.15;
    let ra = 0.7 * 1e5;
    Model {
        name: "Cavity with a conducting wall".into(),
        notes: "Natural convection in a square box of air (Pr 0.7, Gr 10⁵) heated through a solid wall on its right (Kaminski & Prakash, 1986). The wall's outside is warm, the left wall cool; heat conducts through the wall, whose inner face is far from uniform in temperature, then the air carries it across. The wall's conductivity is 5 times the air's (C = 25): the published Nusselt number is 3.42 (Values: the heat through the cool wall, in the units of this dimensionless model, is the Nusselt number). Try the Solid's conductivity: the Nusselt number rises towards that of an ideal wall, 4.08.".into(),
        grid: 0.05,
        shapes: vec![
            rect(1, "Air", 0.0, 0.0, 1.0, 1.0),
            Shape { id: 2, name: "Wall".into(), hole: false, geom: Geom::rect(1.0, 0.0, 1.2, 1.0), edges: vec!["Bottom".into(), "Outside".into(), "Top".into(), "Inner face".into()], solid: Some(Solid { material: "Custom".into(), k: 5.0, rho: 1.0, cp: 1.0 }) },
        ],
        fluid: Fluid { name: "Benchmark air (Pr 0.7, dimensionless)".into(), source: "Density, conductivity, specific heat and expansion 1, viscosity 0.7: the Rayleigh number is 0.7 × gravity.".into(), ..fluid::custom("", 1.0, 0.7, 1.0, 1.0, 1.0) },
        physics: Physics { heat: true, buoyancy: true, gravity: [0.0, -0.7 * ra], t_ref: t0, length: 1.0, depth: 1.0, axisymmetric: false, ..Default::default() },
        boundaries: vec![
            bc(3, "Cool wall", 1, &[3], wall(), HeatBc::Temperature { t: t0 - 0.5 }),
            bc(4, "Warm outside", 2, &[1], wall(), HeatBc::Temperature { t: t0 + 0.5 }),
            Boundary { id: 5, name: "Insulated".into(), edges: vec![EdgeRef { shape: 1, edge: 0 }, EdgeRef { shape: 1, edge: 2 }, EdgeRef { shape: 2, edge: 0 }, EdgeRef { shape: 2, edge: 2 }], kind: wall(), heat: HeatBc::Insulated },
        ],
        mesh: MeshSettings { size: 0.04, wall: 0.3, ..Default::default() },
        monitors: vec![mon("Heat through the cool wall", MonitorKind::HeatFlow { boundary: 3 })],
        lines: vec![Line { name: "Mid-height".into(), a: [0.0, 0.5], b: [1.2, 0.5], n: 121 }],
        view: View { field: "temperature".into(), map: "inferno".into(), ..Default::default() },
        ..Default::default()
    }
}

/// An aluminium base plate under the floor of an air channel, heated from below, with one
/// aluminium fin standing up into the air (0.2.7).
pub fn fin_in_air() -> Model {
    let t0 = 293.15;
    let alu = || Some(Solid { material: "Aluminium".into(), k: 237.0, rho: 2702.0, cp: 903.0 });
    let solid = |id: u32, name: &str, x0: f64, y0: f64, x1: f64, y1: f64, edges: [&str; 4]| Shape { id, name: name.into(), hole: false, geom: Geom::rect(x0, y0, x1, y1), edges: edges.iter().map(|e| e.to_string()).collect(), solid: alu() };
    Model {
        name: "Aluminium fin in an air stream".into(),
        notes: "Air at 20 °C flows at 0.1 m/s (mean) through a channel 40 mm high, over an aluminium base plate set into its floor and heated from below at 250 W/m² (10 W per metre depth), with one aluminium fin 3 mm thick standing 20 mm up into the air. Heat conducts through the plate and up the fin, and the air carries it away. Values › Solids gives the plate's and the fin's temperatures; Values › Boundaries the heat each part gives. Try a copper fin, a taller fin, or a slower stream; or make the fin's role Add to see the plate on its own.".into(),
        grid: 0.005,
        shapes: vec![
            rect(1, "Channel", 0.0, 0.0, 0.15, 0.04),
            solid(2, "Base plate", 0.05, -0.005, 0.09, 0.0, ["Heated face", "Plate end", "Plate top", "Plate start"]),
            solid(3, "Fin", 0.0685, 0.0, 0.0715, 0.02, ["Fin foot", "Fin back", "Fin top", "Fin front"]),
        ],
        fluid: fluid::preset("air", 293.15).expect("air"),
        physics: Physics { heat: true, buoyancy: false, length: 0.04, t_ref: t0, ..Default::default() },
        boundaries: vec![
            bc(4, "Inlet", 1, &[3], BcKind::inlet(0.1, Profile::Parabolic), HeatBc::Temperature { t: t0 }),
            bc(5, "Outlet", 1, &[1], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
            Boundary { id: 6, name: "Channel walls".into(), edges: vec![EdgeRef { shape: 1, edge: 0 }, EdgeRef { shape: 1, edge: 2 }], kind: wall(), heat: HeatBc::Insulated },
            bc(7, "Heated face", 2, &[0], wall(), HeatBc::Flux { q: 250.0 }),
            Boundary { id: 8, name: "Plate ends".into(), edges: vec![EdgeRef { shape: 2, edge: 1 }, EdgeRef { shape: 2, edge: 3 }], kind: wall(), heat: HeatBc::Insulated },
        ],
        mesh: MeshSettings { size: 0.003, wall: 0.6, refine: vec![Refine { at: Target::Edge { shape: 3, edge: 1 }, size: 0.0008 }, Refine { at: Target::Edge { shape: 3, edge: 3 }, size: 0.0008 }, Refine { at: Target::Edge { shape: 3, edge: 2 }, size: 0.0008 }], ..Default::default() },
        monitors: vec![mon("Heat into the plate", MonitorKind::HeatFlow { boundary: 7 }), mon("Outlet temperature", MonitorKind::MeanTemperature { boundary: 5 })],
        view: View { field: "temperature".into(), map: "inferno".into(), ..Default::default() },
        // Picard settles the flow round the fin first: Newton straight away wanders.
        solver: SolverSettings { picard: 8, ..Default::default() },
        ..Default::default()
    }
}

/// A heat sink seen from the side (0.2.8): an aluminium base set into the floor of an air
/// channel, heated from below, with five fins standing across the flow.
pub fn heatsink_row() -> Model {
    let t0 = 293.15;
    let alu = || Some(Solid { material: "Aluminium".into(), k: 237.0, rho: 2702.0, cp: 903.0 });
    let (x0, pitch, thick, tall, n) = (0.05, 0.012, 0.002, 0.012, 5);
    let base_end = x0 + pitch * n as f64;
    let mut shapes = vec![
        rect(1, "Channel", 0.0, 0.0, base_end + 0.08, 0.03),
        Shape { id: 2, name: "Base".into(), hole: false, geom: Geom::rect(x0, -0.004, base_end, 0.0), edges: vec!["Heated face".into(), "Base end".into(), "Base top".into(), "Base start".into()], solid: alu() },
    ];
    let mut refine = vec![];
    for i in 0..n {
        let id = 3 + i as u32;
        let x = x0 + pitch * (i as f64 + 0.5) - thick / 2.0;
        shapes.push(Shape { id, name: format!("Fin {}", i + 1), hole: false, geom: Geom::rect(x, 0.0, x + thick, tall), edges: vec!["".into(); 4], solid: alu() });
        refine.extend((1..4).map(|e| Refine { at: Target::Edge { shape: id, edge: e }, size: 0.001 }));
    }
    Model {
        name: "Heat sink with five fins".into(),
        notes: "A heat sink seen from the side. Air at 20 °C flows at 0.2 m/s (mean) through a channel 30 mm high, over an aluminium base set into its floor and heated from below at 500 W/m² (30 W per metre depth), with five fins 2 mm thick and 12 mm tall standing across the flow. Values › Solids gives the heat each part hands to the air and its surface efficiency: the first fin, in the coolest air, gives the most; the fins behind it sit partly in the wake of the one ahead. Try taller or fewer fins, copper, or a faster stream, and compare the base's highest temperature.".into(),
        grid: 0.005,
        shapes,
        fluid: fluid::preset("air", 293.15).expect("air"),
        physics: Physics { heat: true, buoyancy: false, length: 0.03, t_ref: t0, ..Default::default() },
        boundaries: vec![
            bc(10, "Inlet", 1, &[3], BcKind::inlet(0.2, Profile::Parabolic), HeatBc::Temperature { t: t0 }),
            bc(11, "Outlet", 1, &[1], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
            Boundary { id: 12, name: "Channel walls".into(), edges: vec![EdgeRef { shape: 1, edge: 0 }, EdgeRef { shape: 1, edge: 2 }], kind: wall(), heat: HeatBc::Insulated },
            bc(13, "Heated face", 2, &[0], wall(), HeatBc::Flux { q: 500.0 }),
            Boundary { id: 14, name: "Base ends".into(), edges: vec![EdgeRef { shape: 2, edge: 1 }, EdgeRef { shape: 2, edge: 3 }], kind: wall(), heat: HeatBc::Insulated },
        ],
        mesh: MeshSettings { size: 0.003, wall: 0.6, refine, ..Default::default() },
        monitors: vec![mon("Pressure drop", MonitorKind::PressureDrop { from: 10, to: 11 }), mon("Outlet temperature", MonitorKind::MeanTemperature { boundary: 11 })],
        view: View { field: "temperature".into(), map: "inferno".into(), ..Default::default() },
        solver: SolverSettings { picard: 8, ..Default::default() },
        ..Default::default()
    }
}

/// The tutorial (Help › Tutorial): water at 20 °C flows slowly past a rod kept at 40 °C, in a
/// channel 6 cm high. It uses every view, and carries a note on each saying how it was filled in.
pub fn tutorial() -> Model {
    use crate::params::{Param, Sweep, Use};
    let note = |v: &str, t: &str| (v.to_string(), t.to_string());
    Model {
        name: "Tutorial: a warm rod in a water channel".into(),
        notes: "Water at 20 °C flows at 3 mm/s (mean) through a channel 6 cm high, past a rod 16 mm across kept at 40 °C. The Reynolds number on the rod is about 48: a pair of eddies sits behind it and the flow stays steady. How much heat does the rod give the water, and how does it change with the speed?".into(),
        grid: 0.005,
        shapes: vec![
            rect(1, "Channel", 0.0, 0.0, 0.3, 0.06),
            Shape { id: 2, name: "Rod".into(), hole: true, geom: Geom::Circle { c: [0.06, 0.03], r: 0.008 }, edges: vec!["Rod".into()], solid: None },
        ],
        fluid: fluid::preset("water", 293.15).expect("water"),
        physics: Physics { heat: true, buoyancy: false, length: 0.016, t_ref: 293.15, ..Default::default() },
        boundaries: vec![
            bc(3, "Inlet", 1, &[3], BcKind::inlet(0.003, Profile::Parabolic), HeatBc::Temperature { t: 293.15 }),
            bc(4, "Outlet", 1, &[1], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
            bc(5, "Channel walls", 1, &[0, 2], wall(), HeatBc::Insulated),
            bc(6, "Rod", 2, &[0], wall(), HeatBc::Temperature { t: 313.15 }),
        ],
        mesh: MeshSettings { size: 0.004, wall: 0.7, wake: 0.5, refine: vec![Refine { at: Target::Edge { shape: 2, edge: 0 }, size: 0.0008 }], ..Default::default() },
        monitors: vec![mon("Drag on the rod", MonitorKind::Drag { boundary: 6 }), mon("Heat from the rod", MonitorKind::HeatFlow { boundary: 6 }), mon("Outlet temperature", MonitorKind::MeanTemperature { boundary: 4 })],
        probes: vec![Probe { name: "Behind the rod".into(), x: 0.085, y: 0.03, z: 0.0 }],
        lines: vec![Line { name: "Across the wake".into(), a: [0.12, 0.0], b: [0.12, 0.06], n: 201 }],
        seeds: vec![Seed { name: "Upstream".into(), a: [0.01, 0.004], b: [0.01, 0.056], n: 14 }],
        formulas: vec![FieldFormula { name: "Temperature rise".into(), expr: "T - 293.15".into(), kind: "dtemp".into() }],
        view: View { field: "temperature".into(), ..Default::default() },
        params: vec![Param { name: "U".into(), value: 0.003, kind: "speed".into(), note: "Mean speed of the water coming in".into() }],
        uses: vec![Use { target: "bc:3.speed".into(), expr: "U".into() }],
        sweep: Sweep { param: "U".into(), values: vec![0.0015, 0.003, 0.006] },
        tour: [
            note("geometry", "The flow region is a rectangle 30 cm long and 6 cm high (the Channel). The rod is a circle 16 mm across, set to subtract, so it is a body in the flow.\n\n• Rectangle and Circle draw them; the sizes were then typed on the right.\n• Each edge has a name (Inlet, Outlet, Rod…), so the boundaries can be found by name.\n• Geometry › Sketch would draw the same with dimensions and constraints."),
            note("physics", "Water at 20 °C, from Fluid › Water. Heat is on, so the temperature is solved too; buoyancy is off, because at these speeds and this small a temperature difference the flow is driven by the inlet.\n\n• Inlet: a fully developed (parabolic) profile with a mean speed set by the parameter U (3 mm/s), at 20 °C.\n• Outlet: pressure 0, insulated.\n• Channel walls: walls, insulated.\n• Rod: a wall held at 40 °C.\n\nThe Reynolds number on the rod, about 48, is shown on the right: laminar and steady."),
            note("mesh", "The mesh is automatic: elements of 4 mm, smaller at the walls and in the wake, and 0.8 mm on the rod (Mesh › Refine on its edge), where the velocity and temperature change fastest.\n\n• Generate Mesh builds it and reports its quality.\n• Mesh › Adaptive refinement could refine it further where the estimated error is largest, watching the heat from the rod."),
            note("solve", "Solve meshes the model, checks it and solves. Three monitors are followed while it solves: the drag on the rod, the heat from the rod and the temperature of the water leaving.\n\n• The residuals fall to the tolerance in a few Newton steps.\n• The monitors settle long before that: the numbers have converged too."),
            note("results", "The view is coloured by temperature: the warm wake of the rod is thin, because heat diffuses slowly in water compared with how fast it is carried (Prandtl number 7).\n\n• Particle paths start from the seed line upstream; the dots mark equal steps of time, so close dots are slow water near the walls.\n• Colour by › Temperature rise is a field from a formula (T − 293.15), set up under Fields from formulas on the right.\n• Point at the view to read the values under the pointer."),
            note("values", "Every number of the solution: the monitors, each boundary's flow, pressure, force and heat, the flow and heat across the plot line, the particle times, and the balances.\n\n• Net flow through all boundaries should be near zero (mass conservation).\n• Heat conducted in through the rod should match the heat carried out by the flow."),
            note("plots", "A probe behind the rod and a line across the wake, 12 cm along. The line's chart shows any value along it; the flow across it equals the flow in, and with heat it also gives the heat carried across and the mean temperature of the water crossing it."),
            note("sweep", "The parameter U drives the inlet speed. The sweep solves the model at 1.5, 3 and 6 mm/s and tabulates every monitor: run it with Sweep › Run to see how the heat from the rod grows with the speed."),
            note("checks", "The setup check runs before every solve and lists what would stop it: an edge without a boundary, no outlet, a flow that is probably turbulent. Here everything is in place."),
            note("verification", "Every release of Datum Flow is checked against exact solutions and published benchmarks; this page shows the report of the version you are using. The rows on flow past a cylinder and on heat transfer are the closest relatives of this tutorial."),
        ].into_iter().collect(),
        ..Default::default()
    }
}

/// The step of Armaly et al. (1983): inlet channel 5.2 mm high, step 4.9 mm, air.
/// `re` is their Reynolds number: mean inlet speed × twice the inlet height / ν.
pub fn step(re: f64) -> Model {
    let (h, s) = (0.0052, 0.0049);
    let air = fluid::preset("air", 293.15).expect("air");
    let speed = re * air.nu() / (2.0 * h);
    let (up, down) = (4.0 * s, 30.0 * s);
    Model {
        name: format!("Backward-facing step, Re {re:.0}"),
        notes: "Air flows from a narrow channel over a step into a wider one (the geometry of Armaly et al., 1983). Behind the step the flow turns back on itself; the streamlines show where it reattaches to the bottom wall. The Reynolds number uses the mean inlet speed and twice the inlet height.".into(),
        grid: 0.001,
        shapes: vec![Shape {
            id: 1, name: "Step channel".into(), hole: false,
            geom: Geom::poly(&[[-up, s], [0.0, s], [0.0, 0.0], [down, 0.0], [down, s + h], [-up, s + h]]),
            edges: vec!["Inlet floor".into(), "Step face".into(), "Floor".into(), "Outlet".into(), "Roof".into(), "Inlet".into()],
            solid: None,
        }],
        fluid: air,
        physics: Physics { length: 2.0 * h, ..Default::default() },
        boundaries: vec![
            bc(2, "Inlet", 1, &[5], BcKind::inlet(speed, Profile::Parabolic), HeatBc::Insulated),
            bc(3, "Outlet", 1, &[3], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
            bc(4, "Walls", 1, &[0, 1, 2, 4], wall(), HeatBc::Insulated),
        ],
        mesh: MeshSettings { size: 0.0012, wall: 0.6, corner: 0.25, ..Default::default() },
        monitors: vec![mon("Pressure drop", MonitorKind::PressureDrop { from: 2, to: 3 })],
        lines: vec![Line { name: "Just above the floor".into(), a: [0.0, 0.0001], b: [down, 0.0001], n: 301 }],
        ..Default::default()
    }
}

/// The differentially heated square cavity of de Vahl Davis (1983): left wall warm, right wall
/// cool, top and bottom insulated, Prandtl number 0.71. The fluid and gravity are chosen so the
/// side is 1 m, the temperature difference 1 K and the Rayleigh number exactly `ra`.
pub fn heated_cavity(ra: f64) -> Model {
    let t0 = 293.15;
    let exp = ra.log10().round();
    Model {
        name: format!("Heated cavity, Ra 1e{exp:.0}"),
        notes: "A closed square box with a warm left wall and a cool right wall (de Vahl Davis, 1983). Warm fluid rises along the left wall and sinks along the right one. The Nusselt number says how much more heat crosses the box than by conduction alone: 1.118, 2.243, 4.519 and 8.800 at Rayleigh numbers 10³ to 10⁶.".into(),
        grid: 0.05,
        shapes: vec![rect(1, "Cavity", 0.0, 0.0, 1.0, 1.0)],
        fluid: Fluid { name: "Benchmark fluid (Pr = 0.71)".into(), source: "Chosen so the Prandtl number is 0.71 and the Rayleigh number equals gravity ÷ 0.71: density 1, viscosity 0.71, conductivity 1, specific heat 1, expansion 1.".into(), ..fluid::custom("", 1.0, 0.71, 1.0, 1.0, 1.0) },
        physics: Physics { heat: true, buoyancy: true, gravity: [0.0, -ra * 0.71], t_ref: t0, length: 1.0, depth: 1.0, axisymmetric: false, ..Default::default() },
        boundaries: vec![
            bc(2, "Warm wall", 1, &[3], wall(), HeatBc::Temperature { t: t0 + 0.5 }),
            bc(3, "Cool wall", 1, &[1], wall(), HeatBc::Temperature { t: t0 - 0.5 }),
            bc(4, "Insulated walls", 1, &[0, 2], wall(), HeatBc::Insulated),
        ],
        mesh: MeshSettings { size: if ra > 2e5 { 0.03 } else { 0.04 }, wall: if ra > 2e5 { 0.3 } else { 0.5 }, ..Default::default() },
        monitors: vec![mon("Nusselt number, warm wall", MonitorKind::Nusselt { boundary: 2 }), mon("Heat into the fluid", MonitorKind::HeatFlow { boundary: 2 })],
        lines: vec![Line { name: "Mid-height".into(), a: [0.0, 0.5], b: [1.0, 0.5], n: 101 }],
        view: View { field: "temperature".into(), map: "inferno".into(), ..Default::default() },
        ..Default::default()
    }
}

/// One passage of a plate-fin heat sink, seen from above: air at 20 °C enters at 1 m/s and passes
/// between two fins held at 60 °C. Half a passage is modelled, with symmetry lines.
pub fn heatsink() -> Model {
    let (l, gap, fin, up, down) = (0.05, 0.002, 0.001, 0.01, 0.015);
    let top = gap + fin;
    Model {
        name: "Heat-sink fin channel".into(),
        notes: "Half of one passage between two fins of a heat sink, seen from above. The bottom edge is the middle of the passage and the top edges are the middle of the fin's row (symmetry lines). Air at 20 °C enters at 1 m/s; the fin is held at 60 °C all over, an ideal fin (seen from above, its base and the heat reaching it are out of the drawing). Read the pressure drop and the heat removed (per metre of fin height) in Results › Values. For fins that conduct their heat out from a heated base, see Heat sink with five fins.".into(),
        grid: 0.001,
        shapes: vec![Shape {
            id: 1, name: "Passage".into(), hole: false,
            geom: Geom::poly(&[[-up, 0.0], [l + down, 0.0], [l + down, top], [l, top], [l, gap], [0.0, gap], [0.0, top], [-up, top]]),
            edges: vec!["Mid-passage".into(), "Outlet".into(), "Behind the fin".into(), "Fin back".into(), "Fin side".into(), "Fin front".into(), "Ahead of the fin".into(), "Inlet".into()],
            solid: None,
        }],
        fluid: fluid::preset("air", 293.15).expect("air"),
        physics: Physics { heat: true, buoyancy: false, length: 2.0 * gap, ..Default::default() },
        boundaries: vec![
            bc(2, "Inlet", 1, &[7], BcKind::inlet(1.0, Profile::Uniform), HeatBc::Temperature { t: 293.15 }),
            bc(3, "Outlet", 1, &[1], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
            bc(4, "Fin", 1, &[3, 4, 5], wall(), HeatBc::Temperature { t: 333.15 }),
            bc(5, "Symmetry", 1, &[0, 2, 6], BcKind::Symmetry, HeatBc::Insulated),
        ],
        mesh: MeshSettings { size: 0.0005, wall: 0.4, corner: 0.3, ..Default::default() },
        monitors: vec![
            mon("Pressure drop", MonitorKind::PressureDrop { from: 2, to: 3 }),
            mon("Heat removed from the fin", MonitorKind::HeatFlow { boundary: 4 }),
            mon("Outlet temperature", MonitorKind::MeanTemperature { boundary: 3 }),
        ],
        view: View { field: "temperature".into(), map: "inferno".into(), ..Default::default() },
        ..Default::default()
    }
}

/// The cylinder channel of Schäfer & Turek's 3D case (3D-1Z, Re 20): a duct 2.5 m long with a
/// square section 0.41 m across, a cylinder of diameter 0.1 m through it at (0.5, 0.2), extruded
/// 0.41 m; the inflow developed in both directions across the duct (mean 0.2 m/s, Um = 0.45 m/s),
/// the end caps fixed walls; probes at the benchmark's two pressure points.
pub fn duct_3d() -> Model {
    let mut m = cylinder();
    m.name = "Cylinder in a square duct, Re 20 (3D)".into();
    m.notes = "The 3D benchmark of Schäfer & Turek (1996), case 3D-1Z: a square duct 0.41 m across and 2.5 m long, with a cylinder of diameter 0.1 m standing across it, slightly off the middle. The inflow is developed across both directions of the duct (mean 0.2 m/s, 0.45 m/s at the centre); the front and back of the duct are walls. Mesh › 3D Mesh fills it with 27-node bricks; Solve solves it in 3D. Published intervals (1996): drag coefficient 6.05 to 6.25, lift coefficient 0.008 to 0.010, pressure difference between the probes 0.165 to 0.175 Pa; John (2002) computed 6.18533, 0.0094010 and 0.17083 Pa. Coefficients are 2 F / (ρ U² D H): the force × 1219.5 here.".into();
    m.shapes[0].geom = Geom::rect(0.0, 0.0, 2.5, 0.41);
    m.shapes[1].geom = Geom::Circle { c: [0.5, 0.2], r: 0.05 };
    m.boundaries[0].kind = BcKind::inlet(0.2, Profile::Duct);
    m.lines.clear();
    m.probes = vec![Probe { name: "Front of the cylinder".into(), x: 0.45, y: 0.2, z: 0.205 }, Probe { name: "Back of the cylinder".into(), x: 0.55, y: 0.2, z: 0.205 }];
    m.three = Some(Three { sweep: Sweep3::Extrude { depth: 0.41 }, ..Default::default() });
    m
}

/// An example or template by its id.
/// Water in a round pipe that doubles in diameter, solved axisymmetric: the region is the half
/// section above the axis (x along the pipe, y the radius).
pub fn pipe_expansion() -> Model {
    let pts = [[0.0, 0.0], [0.15, 0.0], [0.15, 0.01], [0.03, 0.01], [0.03, 0.005], [0.0, 0.005]];
    let mut m = Model {
        name: "Pipe with a sudden expansion".into(),
        notes: "Water flows through a 10 mm pipe into a 20 mm pipe. The model is axisymmetric: only the half section above the axis is drawn (x along the pipe, y the radius), and the flow rates, forces and pressure drops are for the whole round pipe. Look at the ring-shaped eddy in the corner past the step, and how far it reaches.".into(),
        grid: 0.0025,
        shapes: vec![Shape { id: 1, name: "Pipe".into(), hole: false, geom: Geom::poly(&pts), edges: vec!["Axis".into(), "Outlet".into(), "Wide wall".into(), "Step".into(), "Narrow wall".into(), "Inlet".into()], solid: None }],
        fluid: fluid::preset("water", 293.15).expect("water"),
        boundaries: vec![
            bc(2, "Inlet", 1, &[5], BcKind::inlet(0.01, Profile::Parabolic), HeatBc::Insulated),
            bc(3, "Outlet", 1, &[1], BcKind::Outlet { pressure: 0.0 }, HeatBc::Insulated),
            bc(4, "Walls", 1, &[2, 3, 4], wall(), HeatBc::Insulated),
            bc(5, "Axis", 1, &[0], BcKind::Symmetry, HeatBc::Insulated),
        ],
        mesh: MeshSettings { size: 0.001, ..Default::default() },
        monitors: vec![mon("Pressure drop", MonitorKind::PressureDrop { from: 2, to: 3 }), mon("Flow rate out", MonitorKind::FlowRate { boundary: 3 })],
        ..Default::default()
    };
    m.physics.axisymmetric = true;
    m
}

/// One section of an endless row of cylinders across a stream: the flow leaving the right comes
/// back on the left (periodic), driven by a pressure drop; the lines between neighbouring rows
/// are symmetry (slip) lines.
pub fn cylinder_row() -> Model {
    Model {
        name: "Row of cylinders, one section".into(),
        notes: "One repeating section of an endless row of cylinders in water. The left and right edges are a periodic pair: what leaves on the right comes back on the left, 0.02 Pa higher. The top and bottom are symmetry lines between rows. Look at the drag on the cylinder and the flow rate the pressure drop drives.".into(),
        grid: 0.002,
        shapes: vec![
            rect(1, "Section", 0.0, 0.0, 0.04, 0.02),
            Shape { id: 2, name: "Cylinder".into(), hole: true, geom: Geom::Circle { c: [0.02, 0.01], r: 0.004 }, edges: vec!["Cylinder".into()], solid: None },
        ],
        fluid: fluid::preset("water", 293.15).expect("water"),
        boundaries: vec![
            bc(3, "Upstream", 1, &[3], BcKind::Periodic { partner: 4, pressure_drop: -0.02 }, HeatBc::Insulated),
            bc(4, "Downstream", 1, &[1], BcKind::Periodic { partner: 3, pressure_drop: 0.02 }, HeatBc::Insulated),
            bc(5, "Between rows", 1, &[0, 2], BcKind::Symmetry, HeatBc::Insulated),
            bc(6, "Cylinder", 2, &[0], wall(), HeatBc::Insulated),
        ],
        mesh: MeshSettings { size: 0.001, ..Default::default() },
        monitors: vec![mon("Drag on the cylinder", MonitorKind::Drag { boundary: 6 }), mon("Flow through the section", MonitorKind::FlowRate { boundary: 4 })],
        ..Default::default()
    }
}

pub fn example(id: &str) -> Option<Model> {
    let mut m = match id {
        "cavity-100" => cavity(100.0),
        "cavity-1000" => cavity(1000.0),
        "cavity-start" => {
            let mut m = cavity(100.0);
            m.name = "Cavity started from rest".into();
            m.notes = "The lid-driven cavity at Re 100, followed in time: the fluid is at rest and the lid starts at 1 m/s at t = 0. Solve, then open Solve › Monitors: the speed at the centre rises, overshoots a little and settles on the steady value of the Lid-driven cavity, Re 100, after about 10 s. The steps are chosen for accuracy: very short at the start, longer as the flow settles.".into();
            m.solver.time = TimeSettings { on: true, end: 12.0, ..Default::default() };
            m.monitors.push(mon("Drag on the lid", MonitorKind::Drag { boundary: 2 }));
            m
        }
        "cavity-thinning" => {
            let mut m = cavity(100.0);
            m.name = "Cavity, shear-thinning fluid".into();
            m.notes = "The lid-driven cavity at Re 100 with a power-law fluid, n = 0.5 (K = 0.01 Pa·sⁿ, Re = ρ U²⁻ⁿ Lⁿ / K). Compare it with the Newtonian Lid-driven cavity, Re 100: the fluid thins where the lid shears it, so the eddy sits higher and nearer the corner. Its centre and strength are checked against Li et al. (2014) in Help › Verification.".into();
            m.fluid.viscosity = Viscosity::PowerLaw { k: 0.01, n: 0.5 };
            m.fluid.name = "Power-law benchmark fluid (n = 0.5)".into();
            m
        }
        "tutorial" => tutorial(),
        "channel" => channel(),
        "channel-turbulent" => channel_turbulent(),
        "cylinder" => cylinder(),
        "cylinder-100" => cylinder_shedding(),
        "step" => step(100.0),
        "cylinder-row" => cylinder_row(),
        "pipe-expansion" => pipe_expansion(),
        "duct-3d" => duct_3d(),
        "heated-1e3" => heated_cavity(1e3),
        "heated-1e4" => heated_cavity(1e4),
        "heated-1e5" => heated_cavity(1e5),
        "heated-1e6" => heated_cavity(1e6),
        "heated-warming" => {
            let mut m = heated_cavity(1e5);
            m.name = "Heated cavity warming up".into();
            m.notes = "The heated cavity at Ra 10⁵, followed in time: the fluid starts at rest at the cool wall's temperature, and the warm wall heats it. Warm fluid rises along the warm wall and spreads under the lid; the roll forms and the box warms to the average of the two walls. Open Solve › Monitors: the heat stored in the fluid rises and levels off, and the warm wall's Nusselt number falls from a large value (a thin layer at the start) to the steady 4.52. The player over the view plays the warming back; Values › Balances checks that the heat conducted in equals the rate the fluid stores it (the box is closed).".into();
            m.solver.time = TimeSettings { on: true, end: 0.6, start_temperature: 293.15 - 0.5, ..Default::default() };
            m.monitors.push(mon("Heat stored in the fluid", MonitorKind::HeatStored));
            m.monitors.push(mon("Temperature at the centre", MonitorKind::Temperature { x: 0.5, y: 0.5 }));
            m
        }
        "conducting-wall" => conducting_wall(),
        "fin-in-air" => fin_in_air(),
        "heatsink-row" => heatsink_row(),
        "heatsink" => heatsink(),
        "empty" => Model::default(),
        _ => return None,
    };
    m.normalize();
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_example_is_sound_and_fully_bounded() {
        for (id, title, _) in EXAMPLES {
            let m = example(id).unwrap_or_else(|| panic!("{id}"));
            let mut n = m.clone();
            assert!(n.normalize().is_empty() && n == m, "{id} changes when normalised");
            if id == "empty" { continue; }
            assert!(m.check_geometry().is_ok(), "{title}");
            assert!(m.all_edges().iter().all(|e| m.boundary_of(*e).is_some() || m.interface(*e)), "{title}: an edge has no boundary");
            // The file round-trips exactly.
            let (back, notes) = crate::file::read(&crate::file::write(&m)).unwrap();
            assert!(notes.is_empty() && back == m, "{title}: {notes:?}");
        }
        assert!(TEMPLATES.iter().all(|(id, _)| example(id).is_some()) && example("nope").is_none());
        // Every example but the empty one sits in a folder of File › Examples.
        assert!(EXAMPLES.iter().all(|(id, _, _)| (*id == "empty") == folder(id).is_empty()));
    }
    #[test]
    fn the_benchmark_numbers_are_exact() {
        let c = cylinder();
        // Re = U D / ν = 0.2 × 0.1 / 0.001.
        assert!((0.2 * 0.1 / c.fluid.nu() - 20.0).abs() < 1e-12);
        let h = heated_cavity(1e5);
        // Ra = g β ΔT L³ / (ν α), Pr = 0.71.
        assert!((h.physics.gravity[1].abs() * h.fluid.beta / (h.fluid.nu() * h.fluid.alpha()) - 1e5).abs() < 1e-6 && (h.fluid.pr() - 0.71).abs() < 1e-12);
        // Through `example` too (loading must not clamp the benchmark's gravity).
        for (id, ra) in [("heated-1e3", 1e3), ("heated-1e4", 1e4), ("heated-1e5", 1e5), ("heated-1e6", 1e6)] {
            let n = crate::numbers::numbers(&example(id).unwrap());
            assert!((n.ra - ra).abs() < 1e-6 * ra, "{id}: {}", n.ra);
        }
        let s = step(100.0);
        let BcKind::Inlet { speed, .. } = s.boundaries[0].kind else { panic!() };
        assert!((speed * 0.0104 / s.fluid.nu() - 100.0).abs() < 1e-9);
    }
}
