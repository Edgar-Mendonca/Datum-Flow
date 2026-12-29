# Reference values on file

The papers and book chapters the user supplied (2026-11-28 and 2026-12-10), and the values in them that the verification report uses or will use. Each value was read from the original; the equation or table is given so it can be checked. The documents themselves are not kept in this public repository.

## In use (0.1.0 to 0.1.9)

| Source | What it gives | Used by |
| --- | --- | --- |
| Botella & Peyret (1998) | Lid-driven cavity, Re 1000: Tables 6, 9, 10 | Cavity benchmark rows |
| de Vahl Davis (1983) | Heated cavity, Ra 10³–10⁶: Table V values, Table VII error estimates | Heated cavity rows |
| Schäfer & Turek (1996), the paper and the benchmark report | Cylinder in a channel 2D-1: definitions, Table 3 intervals; 2D-2 and 2D-3 (time-dependent) definitions | Cylinder rows; 0.2.1 |
| Kovasznay (1948) | Exact solution behind a grid, eqs. 9b, 11b, 11c | Order-of-accuracy rows |
| Armaly, Durst, Pereira & Schönung (1983) | Backward-facing step reattachment lengths, Fig. 14 | Step validation rows |
| Celik et al. (2008) | Grid Convergence Index procedure, Table 1 worked examples | `gci.rs` and its tests |

## For coming releases

Shah & London (1978), *Laminar Flow Forced Convection in Ducts*. The definitions are in Chapter II: x* = x/(Dh Pe), Dh the hydraulic diameter, f the Fanning friction factor.

**Chapter VI, parallel plates** (spacing 2b, Dh = 4b), for 0.1.10:

| Quantity | Value | Where |
| --- | --- | --- |
| f Re | 24 | eq. 262 |
| Nu, both walls at one temperature (T) | 7.54070087 | eq. 269 |
| Nu, both walls with equal heat flux (H) | 140/17 = 8.2352941 | eq. 274 |
| Nu, one wall heated, the other insulated (heated wall) | 140/26 = 5.3846154 | eq. 275 |
| Nu, one wall at a temperature, the other insulated | 4.8608125 | eq. 283 |
| Thermal entry (developed flow, T): local and mean Nu against x* | e.g. x* = 0.01: Nu_x 7.7405, Nu_m 9.8249; x* = 0.001: 12.822, 18.752 | Table 31 |
| Hydrodynamic entrance length | L_hy/Dh = 0.3125 + 0.011 Re | eq. 291 |
| Apparent friction in the entrance | f_app Re and K(x) | Table 28 |

**Chapter V, circular duct**, for 0.1.12 (axisymmetric):

| Quantity | Value | Where |
| --- | --- | --- |
| f Re | 16 | eq. 171 |
| Nu, wall at one temperature (T) | 3.6567935 | eq. 172 |
| Nu, uniform wall heat flux (H) | 48/11 = 4.36364 | eq. 183 |
| Hydrodynamic entrance length | L_hy/Dh = 0.59 + 0.056 Re | eq. 194 |
| Thermal entry (T), local and mean Nu against x* | | Table 12 |

**Power-law lid-driven cavity**, for 0.1.11 (non-Newtonian fluids):

| Source | Values | Where |
| --- | --- | --- |
| Neofytou (2005), *Adv. Eng. Software* 36, 664–680 | Primary vortex centre for n = 0.5, 0.75, 1, 1.5 at Re_PL 100 and 500 (quoted in Li et al., Table 1); centre-line velocity profiles (figures); wall shear maximum on the floor for n = 0.5, 1, 1.5 | Table 3 and figures |
| Li, Hong, Shi & Chai (2014), *Commun. Comput. Phys.* 15, 265–284 | Stream function and position of the primary and corner vortices: n = 1.5 for Re 100 to 6000, n = 0.5 for Re 100 to 10 000; comparison with Neofytou and with Bell & Surana | Tables 1–4 |

Example rows to use: n = 1.5, Re 100, ψ_c = −0.11522 at (0.5628, 0.7282); n = 0.5, Re 100, ψ_c = −0.0648 at (0.7168, 0.7826) (Li et al., Tables 3 and 4). Neofytou gives the centre at Re_PL 100 as (0.5647, 0.7240) for n = 1.5 and (0.7166, 0.7804) for n = 0.5. The two papers agree to about 0.5%, which sets the band.

## Keyed in 2026-12-26 from the user's research summary (secondary until checked here)

The user supplied a research summary that names each source, its table or equation, and whether it read the original. The values below are used as it gives them. The report marks them "secondary sources" until the originals are checked here (this session's network cannot reach them).

| Source | Values | Used by |
| --- | --- | --- |
| Schäfer & Turek (1996), *Notes on Numerical Fluid Mechanics* 52, 547–566, Table 4 (case 2D-2) | c_D,max 3.22–3.24; c_L,max 0.99–1.01; St 0.295–0.305; ΔP 2.46–2.50 Pa at t₀ + 1/(2f), t₀ at the largest lift | 2D-2 rows (0.2.1, 0.2.5) |
| FEATFLOW benchmark pages, TU Dortmund, 2D-2; 2014 data `20141124_dfg_bench2_official.zip`, file `bdforces_q2_lv6_dt4` (level 6, k = 1/1600 s) | c_D min/max 3.1642640280 / 3.2273923346; c_L min/max −1.0212876662 / 0.98656549629; period 0.33125 s from lift minima (St = 16/53). Printed tables: level 5 c_L,max 0.9860, c_D,max 3.2122, St 0.30303; level 6 0.9859, 3.2200, 0.30188 | 2D-2 rows (0.2.5) |
| John (2004), *Int. J. Numer. Meth. Fluids* 44, 777–788, eqs. (8)–(10) (case 2D-3) | Inflow and outflow u = sin(πt/8)·6y(0.41 − y)/0.41²; c_D,max 2.950921575 at 3.93625 s; c_L,max 0.47795 at 5.693125 s; Δp(8 s) −0.1116; coefficients with the constant speed 1 m/s | 2D-3 rows (0.2.5) |
| Lienhard & Lienhard, *A Heat Transfer Textbook*, 6th ed. (2024), eqs. (5.34)–(5.36) | Slab with a convective surface: θ = Σ 2 sin λₙ/(λₙ + sin λₙ cos λₙ) cos(λₙ x/L) exp(−λₙ² Fo), λ tan λ = Bi; fin efficiency tanh(mL)/(mL), eq. (4.53) | Convective layer rows (0.2.5); fins (0.2.7) |
| Bergman, Lavine, Incropera & DeWitt, *Fundamentals of Heat and Mass Transfer*, 7th ed. (2011), eqs. (3.15), (3.77), (3.92)–(3.94) | Composite wall with convection; fin with a convective tip; corrected length L + t/2 | 0.2.6, 0.2.7 |
| Kaminski & Prakash (1986), *Int. J. Heat Mass Transfer* 29, 1979–1988, Table 1, eq. (14) | Cavity with a conducting right wall, Pr 0.7, C = k_w L/(k_f t); Nu for Gr 10³ to 10⁷ and C = 5, 25, 50, ∞ at t/L = 0.2 and 0.4 (e.g. Gr 10⁵, t/L 0.2: 2.08, 3.42, 3.72, 4.08). Their grid was 40 × 30 | 0.2.6 |
| Quintero & Vera (2017), *Int. J. Heat Mass Transfer* 104, 1229–1245, Table 2 | Counterflow parallel-plate exchanger, exact outlet bulk temperatures (e.g. Δ_w 10⁻³: 0.4614, 0.5915, 0.8561, 0.9327 for (ξ_L, κ_w) = (1/2, 2), (1/2, 50), (2, 2), (2, 50)) | 0.2.6 |
| Christon, Gresho & Sutton (2002), *Int. J. Numer. Meth. Fluids* 40, 953–980, Table III (Le Quéré's contribution) | 8:1 cavity, Ra 3.4 × 10⁵ on the width, Pr 0.71: mean Nu 4.57946, Nu swing 0.007100, period 3.41150 (time scale W/√(gβΔT W)) | Not used yet (not attempted in 0.2.5) |
| Salari & Knupp (2000), SAND2000-1444, doi 10.2172/759450 | Bibliography of the manufactured-solution method | Citation |

Still missing: Barozzi & Pagliarini (1985) tables; a published 2D heat sink with flow (Sebben & Baliga 1996, ASME HTD 331, 81–93, is the lead).

## Still missing (before 2026-12-26)

- Schäfer & Turek (1996), case 2D-2: the intervals used in 0.2.1 (c_D,max 3.22–3.24, c_L,max 0.99–1.01, St 0.295–0.305) were keyed in from later work quoting the paper, not from the paper's own table; to be checked against it. The benchmark's later reference values for 2D-2 (its results pages) are wanted too: Datum Flow's largest lift, 0.982–0.985, lies under the paper's interval.
- John (2004), *Int. J. Numer. Meth. Fluids* 44, 777–788: tighter reference values for the time-dependent cylinder (2D-3).
- Salari & Knupp (2000), SAND2000-1444: the method of manufactured solutions (optional; the method is used and cited from secondary descriptions).
- For large eddy simulation (0.7.3): Smagorinsky (1963), Germano et al. (1991), Lilly (1992), Moser, Kim & Mansour (1999).

## Keyed in 2026-12-28 from the user's research for 0.2.9–0.2.12

The research says it read each item below in the original where marked **original**; Datum Flow has not re-read these papers itself, so the report still lists them as secondary sources until it does.

**Quintero & Vera (2017), Table 2 (original, manuscript p. 17).** m = 2, k = 1; θₘ₁,out, the cold stream's bulk outlet temperature, 22-term series (22TS):

| Wall ends | Δ_w | (ξ_L, κ_w) = (1/2, 2) | (1/2, 50) | (2, 2) | (2, 50) |
|---|---|---:|---:|---:|---:|
| Insulated | 10⁻³ | 0.4614 | 0.5915 | 0.8561 | 0.9327 |
| Insulated | 10⁻² | 0.4611 | 0.5853 | 0.8560 | 0.9307 |
| Fixed temperatures | 10⁻³ | 0.4537 | 0.5944 | 0.8605 | 0.9333 |
| Fixed temperatures | 10⁻² | 0.4679 | 0.6048 | 0.8597 | 0.9355 |

Definitions confirmed: Pe = 2aV/α (full width), ξ = X/(Pe₁a₁), Δ_w = δ_w/(a₁Pe₁), κ_w = a₁k_w/(δ_wk₁), m = a₂Pe₂/(a₁Pe₁), k = a₁k₂/(a₂k₁); fluid axial conduction left out, wall axial and transverse conduction kept; mixing-cup temperature Eq. (16).

**Iteration counts (original; for comparison only: Q₂–Q₁ quadrilaterals, not Datum Flow's triangles).** Elman, Howle, Shadid, Shuttleworth & Tuminaro (2006), Tables 5.1–5.4: unrestarted GMRES, tolerance 10⁻⁶ relative, last Picard step, exact inner solves, Re = 2/ν. Cavity 64 × 64, Re 100: PCD (Fp) 27, scaled LSC 21; Re 1000: 70 and 55. Cavity 128 × 128, Re 100: 27 and 27; Re 1000: 56 and 45. Step 128 × 384, Re 100: 58 and 29. Elman & Tuminaro (2009), Table 7.1 (step, Re 200) and Elman, Loghin & Wathen (2003), Tables 3.1–3.2 (Newton) also transcribed in the research. Elman, Silvester & Wathen (2014) tables: **not read**.

**Cylinder 2D-1 (original John & Matthies 2001, §5.1, p. 896).** c_D 5.57953523384 and Δp 0.11752016697 are Nabh (1998, p. 74) as quoted there (secondary; the thesis not read); c_L 0.010618948146 is Nabh's, 0.010618937712 John & Matthies' own extrapolation. Bayraktar, Mierka & Turek (2012) is a 3D study and gives no 2D-1 values.

**3D stability (original Boffi, Brezzi & Fortin 2008, Theorem 8.2 and Remark 8.3).** P₂–P₁ on tetrahedra is stable if every tetrahedron has a vertex inside the region (or, weaker, three edges off the boundary whose directions are not coplanar). Bricks: 20-node serendipity with Q₁ pressure leaves the pressure undetermined at closed corners (Šístek et al. 2011, §5.2): use 27-node Q₂ with 8-node Q₁.

**Cylinder 3D (original Schäfer & Turek 1996, Tables 7 and 9).** 3D-1Z (Re 20): c_D 6.05–6.25, c_L 0.008–0.010, ΔP 0.165–0.175. 3D-2Z (Re 100): c_D,max 3.29–3.31, c_L,max −0.011 to −0.008, St 0.29–0.35; no ΔP given. John (2002), Table III (original): extrapolated c_D 6.1853329 (the text uses 6.1853267), c_L 9.4009839e−3, Δp_ref 1.70826996e−1 (at least three digits asserted). Bayraktar et al. (2012) transient values are case 3D-3Z, not 3D-2Z.

**3D lid-driven cavity (original Guermond & Minev 2012, Table II, p. 863).** A 1 × 1 × 2 box (not a cube), Re 1000: centre-line profiles, their own computation and Albensoeder & Kuhlmann (2005) as quoted (secondary). The original cube tables (Ku, Hirsh & Taylor 1987; Albensoeder & Kuhlmann 2005) were not obtained.

## In use from 0.2.12 (3D flow)

How each 3D reference was confirmed, as the user's research of 2026-12-28 records it (the papers were read by that research, not by this program's author; "original" below means the research read the paper itself):

| Source | Values | Confirmed | Rows |
| --- | --- | --- | --- |
| Schäfer & Turek (1996), §§2.1, 2.3, Fig. 3, Table 7 | 3D-1Z geometry and inflow U = 16 Um y z (H − y)(H − z)/H⁴, Um = 0.45 m/s, Ū = 4Um/9 = 0.2 m/s; intervals c_D 6.05–6.25, c_L 0.008–0.010, ΔP 0.165–0.175 Pa between (0.45, 0.20, 0.205) and (0.55, 0.20, 0.205) | original paper | 3D-1Z "within the 1996 interval" rows; the inlet row |
| John (2002), Table III p. 787, §5 pp. 787–788 | c_D 6.1853329 (extrapolated; the text takes 6.1853267), c_L 9.4009839e−3 (extrapolated), Δp_ref 1.70826996e−1 Pa (the mean of his Q2/P1disc level 4 and Q3/P2disc level 3; at least three digits asserted) | original paper | 3D-1Z coefficient rows |
| Guermond & Minev (2012), Table II p. 863, §3.2 | The 1 × 1 × 2 cavity at Re 1000, lid x = 1 moving in +y: v(x) on y = 1/2, z = 1 and u(y) on x = 1/2, z = 1, their own "Present" values (400 × 400 × 800 grid, to t = 250) | original paper | 3D cavity rows |
| Albensoeder & Kuhlmann (2005), as quoted in Guermond & Minev (2012), Table II | The same profiles | secondary (quoted) | in the cavity rows' notes only |
| Boffi, Brezzi & Fortin (2008), eq. (20), Theorem 8.2, Remark 8.3; Šístek et al. (2011), §5.2 | The inf–sup condition behind the diagnostic; P2–P1 stable with an inner vertex per tetrahedron; full Q2–Q1 bricks (not 20-node serendipity) for closed boxes | original (the research) | inf–sup rows |
| White (2006), *Viscous Fluid Flow*, 3rd ed., eqs. (3-47), (3-48) | The series for fully developed flow in a rectangular duct | keyed from the textbook's formulas, checked by their wide-duct limit; not against a printed table | square-duct rows |

**A sign to check against the paper.** As transcribed, Table II's u column has the opposite sign to the flow of a lid at x = 1 moving in +y: such a lid pushes fluid up the wall x = 1, so it must cross x = 1/2 near y = 1 towards −x (u < 0), while the table gives u = +0.47 at y = 0.9063. Datum Flow's computed u has the table's magnitudes with the opposite sign everywhere along the line, so the rows compare with the table's u sign changed and say so. Whether the paper's u is the mirror-image flow's, or the transcription changed a sign, is to be checked against the paper's p. 863.

**Not in use yet:** 3D-2Z (Table 9: c_D,max, c_L,max, St; no ΔP) and Guermond & Minev's start-up profiles (Tables III–X) need flow in time in 3D. The unit-cube cavity tables (Ku, Hirsh & Taylor 1987; Albensoeder & Kuhlmann 2005) were not obtained.

## In use from 0.2.15 (turbulence: the Spalart–Allmaras model)

No paper was supplied for this release and none could be fetched from this session (the NASA Turbulence Modeling Resource, turbmodels.larc.nasa.gov, was not reachable). Every value below was keyed in from the formula as it is widely quoted in the literature and textbooks, from memory, and is marked **secondary** until checked against the original:

| Source | What is used | Confirmed | Rows |
| --- | --- | --- | --- |
| Spalart & Allmaras (1992, AIAA paper 92-0439; 1994, *La Recherche Aérospatiale* 1, 5–21) | The model's equation and constants c_b1 0.1355, σ 2/3, c_b2 0.622, κ 0.41, c_w2 0.3, c_w3 2, c_v1 7.1, c_w1 = c_b1/κ² + (1 + c_b2)/σ; the trip term left out (f_t2 = 0); the model's design property that ν̃ = κ u_τ y next to a wall, down to the wall | secondary (as given on the NASA Turbulence Modeling Resource's SA pages and in textbooks; the papers not read here) | the solver; the inner-layer row |
| Allmaras, Johnson & Spalart (2012), ICCFD7-1902 | The negative-ν̃ branch (c_t3 1.2, c_n1 16, P = c_b1(1 − c_t3)Ω ν̃, D = −c_w1(ν̃/d)², f_n) and the modified vorticity S̃ (c_v2 0.7, c_v3 0.9) | secondary (as above) | the solver |
| Dean (1978), *J. Fluids Eng.* 100, 215–223 | Fully developed channel friction c_f = 0.073 Re_m^(−1/4), Re_m = U_b 2h/ν (valid about 6 × 10³ < Re_m < 6 × 10⁵) | secondary (the formula as quoted, e.g. in Pope 2000, *Turbulent Flows*, §7.1) | channel friction rows |
| Reichardt (1951), *ZAMM* 31, 208–219 | u⁺ = (1/κ) ln(1 + κ y⁺) + 7.8 [1 − e^(−y⁺/11) − (y⁺/11) e^(−y⁺/3)], κ = 0.41 | secondary (as quoted) | channel profile rows |
| White (2006), *Viscous Fluid Flow*, 3rd ed. | The turbulent flat plate's c_f = 0.455/ln²(0.06 Re_x) and C_D = 0.523/ln²(0.06 Re_L); and the power law c_f ≈ 0.027 Re^(−1/7) used only for the setup check's y⁺ estimate | secondary (as quoted; the book not read here) | none yet (the flat plate is explored, not counted: see MEMORY) |
| Irons & Tuck (1969); Küttler & Wall (2008); Mulder & van Leer (1985); Kelley & Keyes (1998) | Methods only: Aitken's relaxation (tried, then replaced), switched evolution relaxation of the CFL number, pseudo-transient continuation | methods, not values | the solver |

**To check against the originals before these rows are counted as "original paper":** Dean's coefficient (0.073) and exponent, Reichardt's constants (7.8, 11, 3) and the κ he used, and White's correlation constants. The NASA Turbulence Modeling Resource's SA results for the flat plate (Rumsey et al.; c_f at x = 0.97 and C_D at Re_L 5 × 10⁶ per unit length) and for the backward-facing step (Driver & Seegmiller 1985) are not on file.
