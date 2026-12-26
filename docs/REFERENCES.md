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

## Still missing

- Schäfer & Turek (1996), case 2D-2: the intervals used in 0.2.1 (c_D,max 3.22–3.24, c_L,max 0.99–1.01, St 0.295–0.305) were keyed in from later work quoting the paper, not from the paper's own table; to be checked against it. The benchmark's later reference values for 2D-2 (its results pages) are wanted too: Datum Flow's largest lift, 0.982–0.985, lies under the paper's interval.
- John (2004), *Int. J. Numer. Meth. Fluids* 44, 777–788: tighter reference values for the time-dependent cylinder (2D-3).
- Salari & Knupp (2000), SAND2000-1444: the method of manufactured solutions (optional; the method is used and cited from secondary descriptions).
- For large eddy simulation (0.7.3): Smagorinsky (1963), Germano et al. (1991), Lilly (1992), Moser, Kim & Mansour (1999).
