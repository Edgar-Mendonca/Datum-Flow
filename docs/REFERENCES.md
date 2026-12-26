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
