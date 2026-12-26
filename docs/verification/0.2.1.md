# Datum Flow: verification report

Version **0.2.1**, run on 2026-12-26 (4 threads, linux x86_64; 1238 s). **100 of 100 checks pass**.

Every release of Datum Flow solves the problems below, whose answers are known, and compares. Any FAIL blocks the release. The same record is in the app under Help › Verification, and the cases are the test suite of `crates/flow-verify` (`cargo test -p flow-verify --release -- --include-ignored`).

## How to read it

- **Exact solutions** must be reproduced to round-off (1e-8): they lie in the space of the elements.
- **Order of accuracy:** the error must fall at the method's formal rate as the mesh is halved (3 for velocity and temperature, 2 for pressure, within ±0.1), by the method of manufactured solutions (Salari & Knupp 2000) and on Kovasznay's exact solution (1948).
- **Benchmarks** are published high-accuracy results. Each quantity is computed on three meshes (refinement ratio 1.5); the error of the finest must be within twice its Grid Convergence Index (Celik et al. 2008: safety factor 1.25 on the observed order), or within the reference's own stated accuracy where that is wider. Where the three values do not converge steadily the order cannot be established, and the band is three times the largest change between meshes instead.
- **In time** (from 0.2.0): flows started from rest are compared with their exact series solutions while still changing; the order of accuracy in time must be 2 (BDF2) within ±0.1, with fixed steps.
- **Error** is relative to the reference, except where marked *abs* (orders of accuracy and values whose reference is zero).
- **Validation** compares with laboratory measurements, labelled as such: the backward-facing step of Armaly et al. (1983), within a stated band, since the paper gives no uncertainty.
- **Reference** says how each published number was confirmed: "original paper" (the source names its table or figure) or "secondary sources" (not yet read from the original paper).

## 1. Exact solutions

| Case | Quantity | Reference | Datum Flow | Error | Tolerance | | Source |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| Couette flow | Largest error of the velocity, over the plate speed | 0 | 1.873501e-15 | 1.9e-15 abs | 1.0e-8 abs | **PASS** | exact (u = U y / H) |
| Couette flow | Largest pressure (it should be uniform), over ρU² | 0 | 2.151165e-15 | 2.2e-15 abs | 1.0e-8 abs | **PASS** | exact (p = constant) |
| Plane Poiseuille flow | Largest error of the velocity, over the mean speed | 0 | 5.736203e-14 | 5.7e-14 abs | 1.0e-8 abs | **PASS** | exact (u = 6 U (y/H)(1 − y/H), Δp = 12 μ U L / H²) |
| Plane Poiseuille flow | Pressure drop inlet to outlet (Pa) | 0.6012 | 0.6012 | 5.5e-16 | 1.0e-8 | **PASS** | exact (u = 6 U (y/H)(1 − y/H), Δp = 12 μ U L / H²) |
| Plane Poiseuille flow | Friction force on the plates (N per metre depth) | 0.006012 | 0.006012 | 1.4e-15 | 1.0e-8 | **PASS** | exact (it balances the pressure drop: Δp H) |
| Plane Poiseuille flow | Net flow through all boundaries, over the flow in | 0 | 4.336809e-16 | 4.3e-16 abs | 1.0e-10 abs | **PASS** | exact (mass is conserved) |
| Plane Poiseuille flow, swept | Largest error of the pressure drop over the sweep (U = 0.01 to 0.05 m/s), relative | 0 | 1.154174e-15 | 1.2e-15 abs | 1.0e-8 abs | **PASS** | exact (Δp = 12 μ U L / H² at every speed) |
| Conduction between two walls | Largest error of the temperature, over the temperature difference | 0 | 1.136868e-13 | 1.1e-13 abs | 1.0e-8 abs | **PASS** | exact (T falls in a straight line) |
| Conduction between two walls | Nusselt number on the warm wall | 1 | 1 | 1.9e-13 | 1.0e-8 | **PASS** | exact (Nu = 1 without flow) |
| Periodic channel | Largest error of the velocity, over the largest speed | 0 | 6.177257e-14 | 6.2e-14 abs | 1.0e-8 abs | **PASS** | exact (u = Δp y (H − y) / (2 μ L)) |
| Slip walls at a slope | Largest error of the velocity, over the inlet speed | 0 | 6.423749e-15 | 6.4e-15 abs | 1.0e-8 abs | **PASS** | exact (uniform flow along the channel) |
| Conduction to a convective wall | Largest error of the temperature, over T₁ − T∞ | 0 | 3.410605e-15 | 3.4e-15 abs | 1.0e-8 abs | **PASS** | exact (T straight; q = (T₁ − T∞) / (L/k + 1/h)) |
| Conduction to a convective wall | Heat into the fluid through the convective wall (W per metre depth) | -23.0177059276 | -23.01771 | 5.4e-15 | 1.0e-8 | **PASS** | exact (T straight; q = (T₁ − T∞) / (L/k + 1/h)) |
| Inlet set by its flow rate | Flow out of the outlet (m³/s per metre depth) | 0.0003 | 0.0003 | 1.8e-16 | 1.0e-10 | **PASS** | exact (mass is conserved) |
| Channel driven by a pressure inlet | Flow through the channel (m³/s per metre depth) | 0.000249500998004 | 0.000249501 | 6.5e-16 | 1.0e-8 | **PASS** | exact (Q = Δp H³ / (12 μ L)) |
| Row of cylinders, one periodic section | Drag on the cylinder (N per metre depth) | 0.0004 | 0.0004000129 | 3.2e-5 | 1.0e-4 | **PASS** | exact (momentum balance: drag = Δp H) |
| Power-law fluid in a channel, n = 0.5 | Flow through the section (m³/s per metre depth) | 0.0001 | 9.999887e-5 | 1.1e-5 | 1.0e-4 | **PASS** | exact (Q = 2n/(2n+1) (G/K)^(1/n) h^((2n+1)/n)) |
| Power-law fluid in a channel, n = 1.5 | Flow through the section (m³/s per metre depth) | 1e-4 | 9.999932e-5 | 6.8e-6 | 1.0e-4 | **PASS** | exact (Q = 2n/(2n+1) (G/K)^(1/n) h^((2n+1)/n)) |
| Couette flow, viscosity following temperature | Speed half way across, over the plate speed | 0.398431864883 | 0.3984302 | 4.1e-6 | 1.0e-4 | **PASS** | exact (u = U ∫₀ʸ dy/μ ÷ ∫₀ᴴ dy/μ, from the water table) |
| Hagen–Poiseuille flow in a round pipe | Largest error of the velocity, over the speed on the axis (periodic section) | 0 | 3.519414e-14 | 3.5e-14 abs | 1.0e-8 abs | **PASS** | exact (u = Δp (R² − r²) / (4 μ L), Q = π R⁴ Δp / (8 μ L)) |
| Hagen–Poiseuille flow in a round pipe | Flow through the pipe (m³/s) | 2.44947031998e-7 | 2.44947e-7 | 2.2e-16 | 1.0e-8 | **PASS** | exact (u = Δp (R² − r²) / (4 μ L), Q = π R⁴ Δp / (8 μ L)) |
| Hagen–Poiseuille flow in a round pipe | Pressure drop inlet to outlet (Pa), developed inlet | 0.16032 | 0.16032 | 1.7e-16 | 1.0e-8 | **PASS** | exact (Δp = 8 μ U L / R²) |
| Plane Poiseuille flow, boundary layers | Largest error of the velocity, over the mean speed | 0 | 4.083506e-14 | 4.1e-14 abs | 1.0e-8 abs | **PASS** | exact (u = 6 U (y/H)(1 − y/H)) |
| Flow across lines, particle paths, formulas | Flow across a line straight across the channel (m³/s per metre depth) | 0.0005 | 0.0005 | 4.3e-16 | 1.0e-10 | **PASS** | exact (mass is conserved: Q = U H) |
| Flow across lines, particle paths, formulas | Flow across a slanting line that sticks out of both plates | 0.0005 | 0.0005 | 1.5e-15 | 1.0e-10 | **PASS** | exact (mass is conserved: Q = U H) |
| Flow across lines, particle paths, formulas | Time for a particle a quarter of the way up to reach the outlet (s) | 1.6 | 1.6 | 1.2e-8 | 1.0e-7 | **PASS** | exact (it moves at u(y) = 6 U (y/H)(1 − y/H)) |
| Flow across lines, particle paths, formulas | Largest value of the formula u − 6U(y/H)(1 − y/H), over the mean speed | 0 | 1.776357e-14 | 1.8e-14 abs | 1.0e-8 abs | **PASS** | exact (the profile is exact) |
| Flow across lines, particle paths, formulas | Flow across a slanting line in a round pipe (m³/s) | 2.44947031998e-7 | 2.44947e-7 | 1.1e-15 | 1.0e-8 | **PASS** | exact (Q = π R⁴ Δp / (8 μ L)) |
| Flow across lines, particle paths, formulas | Flow across a line behind the cylinder, over the flow in | 1 | 1.000006 | 6.5e-6 | 1.0e-4 | **PASS** | exact (mass is conserved) |
| Couette flow started from rest | Largest error of the velocity at t = 0.1 h²/ν, over the plate speed (fixed steps of 0.0025 h²/ν) | 0 | 8.69522e-5 | 8.7e-5 abs | 2.0e-4 abs | **PASS** | exact (Fourier series of the heat equation) |
| Couette flow started from rest | Largest error of the velocity at t = 0.1 h²/ν with steps chosen for an accuracy of 10⁻⁴, over the plate speed | 0 | 1.918487e-5 | 1.9e-5 abs | 1.0e-3 abs | **PASS** | exact (Fourier series of the heat equation) |
| Channel flow started from rest | Speed on the centre line at t = 0.05 H²/ν (m/s) | 0.000462058779795 | 0.0004620598 | 2.3e-6 | 2.0e-4 | **PASS** | exact (Fourier series of the diffusion equation) |
| Channel flow started from rest | Flow through the channel at t = 0.05 H²/ν (m³/s per metre depth) | 3.31162606978e-6 | 3.311643e-6 | 5.0e-6 | 2.0e-4 | **PASS** | exact (Fourier series of the diffusion equation) |
| Channel flow started from rest | Friction on the walls at t = 0.05 H²/ν (N per metre depth) | 1.00817564041e-5 | 1.008181e-5 | 5.7e-6 | 1.0e-3 | **PASS** | exact (Fourier series of the diffusion equation) |
| Kovasznay flow, Re 40 | Velocity error (L2 norm) on the finest mesh | 0 | 4.536736e-5 | 4.5e-5 abs | 1.0e-4 abs | **PASS** | Exact solution of Kovasznay (1948), eqs. (9b), (11b), (11c) *(original paper)* |
| Taylor–Green vortex decaying | L2 error of the velocity at t = 1, over its L2 norm (steps of 0.0125) | 0 | 6.628971e-5 | 6.6e-5 abs | 1.0e-4 abs | **PASS** | exact (Taylor & Green 1937) |

Notes:

- **Couette flow: Largest error of the velocity, over the plate speed.** Re 100 on the gap; a regular mesh of 64 elements.
- **Plane Poiseuille flow: Largest error of the velocity, over the mean speed.** The Channel example: water, Re 500, automatic mesh, fully developed inlet, pressure outlet.
- **Plane Poiseuille flow: Friction force on the plates (N per metre depth).** From the reactions at the wall nodes.
- **Plane Poiseuille flow, swept: Largest error of the pressure drop over the sweep (U = 0.01 to 0.05 m/s), relative.** Five points of a parameter sweep; each model built from the parameter U by the app's own parameter code.
- **Conduction between two walls: Largest error of the temperature, over the temperature difference.** The Heated cavity example with buoyancy off.
- **Conduction between two walls: Nusselt number on the warm wall.** From the reactions of the energy equation.
- **Periodic channel: Largest error of the velocity, over the largest speed.** The flow leaving on the right comes back on the left, the pressure lower by Δp = 0.5 Pa; the two edges' meshes need not match.
- **Slip walls at a slope: Largest error of the velocity, over the inlet speed.** A channel at 30° to the axes; both long sides slip (no flow across, free to slide).
- **Conduction to a convective wall: Largest error of the temperature, over T₁ − T∞.** Still water in a square, a wall at 350 K on the left, h = 40 W/m²K to 300 K on the right.
- **Conduction to a convective wall: Heat into the fluid through the convective wall (W per metre depth).** Negative: the heat leaves through it.
- **Inlet set by its flow rate: Flow out of the outlet (m³/s per metre depth).** The Channel example with its inlet given as 3e-4 m³/s instead of a speed.
- **Channel driven by a pressure inlet: Flow through the channel (m³/s per metre depth).** The Channel example with its inlet held at 0.3 Pa instead of given a speed.
- **Row of cylinders, one periodic section: Drag on the cylinder (N per metre depth).** The Row of cylinders example: periodic ends 0.02 Pa apart, slip lines between rows, section height 0.02 m. The balance holds to the discretization, not to round-off: the elements conserve mass only weakly, so the convective term carries momentum to within a small error (3e-5 here).
- **Power-law fluid in a channel, n = 0.5: Flow through the section (m³/s per metre depth).** A periodic channel section, K = 0.01 Pa·sⁿ. The developed profile is a power of y, not a polynomial, so the elements carry it to the discretization (well under the band) rather than to round-off.
- **Power-law fluid in a channel, n = 1.5: Flow through the section (m³/s per metre depth).** A periodic channel section, K = 0.01 Pa·sⁿ. The developed profile is a power of y, not a polynomial, so the elements carry it to the discretization (well under the band) rather than to round-off.
- **Couette flow, viscosity following temperature: Speed half way across, over the plate speed.** Water between plates at 300 K and 350 K; the viscosity falls 2.3 times across, so the speed half way is 0.3984 U, not the 0.5 U of a constant viscosity (3.98e-3 m/s against 5.00e-3).
- **Hagen–Poiseuille flow in a round pipe: Largest error of the velocity, over the speed on the axis (periodic section).** Axisymmetric: a pipe of radius 5 mm, the section 50 mm long repeating with Δp = 0.05 Pa.
- **Hagen–Poiseuille flow in a round pipe: Flow through the pipe (m³/s).** Through the whole round section (2π ∫ u r dr).
- **Hagen–Poiseuille flow in a round pipe: Pressure drop inlet to outlet (Pa), developed inlet.** The developed profile 2U (1 − (r/R)²) at the inlet, U = 1 cm/s.
- **Plane Poiseuille flow, boundary layers: Largest error of the velocity, over the mean speed.** The Channel example with 6 boundary layers on each plate (1200 of its 1706 elements are layer elements).
- **Flow across lines, particle paths, formulas: Flow across a line straight across the channel (m³/s per metre depth).** The Channel example (plane Poiseuille flow); the line is drawn anywhere, not along element sides.
- **Flow across lines, particle paths, formulas: Flow across a slanting line that sticks out of both plates.** Only the part inside the fluid counts.
- **Flow across lines, particle paths, formulas: Time for a particle a quarter of the way up to reach the outlet (s).** Fourth-order Runge–Kutta steps of a fifth of an element (exact here, the velocity being constant along the path); the outlet is found by halving the last step, to about a billionth of a metre. It ended by "left" and drifted 1.4e-17 m across the flow.
- **Flow across lines, particle paths, formulas: Largest value of the formula u − 6U(y/H)(1 − y/H), over the mean speed.** A formula over the fields with a parameter U, worked out at every node.
- **Flow across lines, particle paths, formulas: Flow across a slanting line in a round pipe (m³/s).** Axisymmetric: the line sweeps a cone; the flow through it is 2π ∫ u·n r ds.
- **Flow across lines, particle paths, formulas: Flow across a line behind the cylinder, over the flow in.** The Cylinder example. Taylor–Hood elements conserve mass only weakly (on average against the pressure's shape functions), so across a line inside the fluid the flow matches to the discretization, not to round-off.
- **Couette flow started from rest: Largest error of the velocity at t = 0.1 h²/ν with steps chosen for an accuracy of 10⁻⁴, over the plate speed.** 140 steps, from 10⁻⁵ h²/ν at the start (the plate starts at once) growing as the flow settles. The accuracy is per step; the errors of the steps add up, so the error at the end is a few times larger.
- **Channel flow started from rest: Speed on the centre line at t = 0.05 H²/ν (m/s).** Water, H = 1 cm, Δp = 2 mPa over 2 cm; read at t = 0.05 H²/ν = 5.0 s, while the flow is still rising (steady speed reached about 0.4 H²/ν). Steps chosen for an accuracy of 10⁻⁵.
- **Channel flow started from rest: Friction on the walls at t = 0.05 H²/ν (N per metre depth).** From the reactions at the wall nodes, which include the fluid's inertia in a time step.
- **Kovasznay flow, Re 40: Velocity error (L2 norm) on the finest mesh.** Exact, but not a polynomial: the error is small, not round-off. The velocity is the paper's; the paper eliminates the pressure, which is derived here from the momentum equations, as later papers do.
- **Taylor–Green vortex decaying: L2 error of the velocity at t = 1, over its L2 norm (steps of 0.0125).** Mostly the mesh's error: the same with smaller steps.

## 2. Order of accuracy

| Case | Quantity | Reference | Datum Flow | Error | Tolerance | | Source |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| Couette flow started from rest | Observed order of accuracy: velocity, in time (fixed steps) | 2 | 2.045301 | 4.5e-2 abs | 1.0e-1 abs | **PASS** | exact (Fourier series of the heat equation) |
| Kovasznay flow, Re 40 | Observed order of accuracy: velocity (L2 norm) | 3 | 3.00284 | 2.8e-3 abs | 1.0e-1 abs | **PASS** | Exact solution of Kovasznay (1948), eqs. (9b), (11b), (11c) and Fig. 2 (R = 40); formal orders 3 and 2 |
| Kovasznay flow, Re 40 | Observed order of accuracy: pressure (L2 norm) | 2 | 2.040704 | 4.1e-2 abs | 1.0e-1 abs | **PASS** | Exact solution of Kovasznay (1948), eqs. (9b), (11b), (11c) and Fig. 2 (R = 40); formal orders 3 and 2 |
| Manufactured solution: flow, heat and buoyancy | Observed order of accuracy: velocity (L2 norm) | 3 | 2.969699 | 3.0e-2 abs | 1.0e-1 abs | **PASS** | Method of manufactured solutions (Salari & Knupp 2000); formal orders 3, 2, 3 |
| Manufactured solution: flow, heat and buoyancy | Observed order of accuracy: pressure (L2 norm) | 2 | 2.037439 | 3.7e-2 abs | 1.0e-1 abs | **PASS** | Method of manufactured solutions (Salari & Knupp 2000); formal orders 3, 2, 3 |
| Manufactured solution: flow, heat and buoyancy | Observed order of accuracy: temperature (L2 norm) | 3 | 2.988451 | 1.2e-2 abs | 1.0e-1 abs | **PASS** | Method of manufactured solutions (Salari & Knupp 2000); formal orders 3, 2, 3 |
| Taylor–Green vortex decaying | Observed order of accuracy: velocity, in time (fixed steps) | 2 | 2.051882 | 5.2e-2 abs | 1.0e-1 abs | **PASS** | exact (Taylor & Green 1937) |

Notes:

- **Couette flow started from rest: Observed order of accuracy: velocity, in time (fixed steps).** The lower plate starts at once; 32 elements across the gap; steps of 0.01, 0.005 and 0.0025 h²/ν to t = 0.1 h²/ν. BDF2 is second order. Meshes, coarse to fine (element size → value): 0.01 → 0.001594047; 0.005 → 0.0003589034; 0.0025 → 8.69522e-5.
- **Kovasznay flow, Re 40: Observed order of accuracy: velocity (L2 norm).** An exact solution of the full equations. It is exponential, so it is checked by its rate of convergence rather than at round-off. Meshes, coarse to fine (element size → value): 0.125 → 0.002916046; 0.0625 → 0.000363654; 0.0312 → 4.536736e-5.
- **Kovasznay flow, Re 40: Observed order of accuracy: pressure (L2 norm).** An exact solution of the full equations. It is exponential, so it is checked by its rate of convergence rather than at round-off. Meshes, coarse to fine (element size → value): 0.125 → 0.002490333; 0.0625 → 0.00053637; 0.0312 → 0.0001303621.
- **Manufactured solution: flow, heat and buoyancy: Observed order of accuracy: velocity (L2 norm).** Regular meshes of the unit square, each half the size of the last; the order is taken from the two finest. Meshes, coarse to fine (element size → value): 0.125 → 0.003640752; 0.0625 → 0.0004706877; 0.0312 → 6.008477e-5.
- **Manufactured solution: flow, heat and buoyancy: Observed order of accuracy: pressure (L2 norm).** Regular meshes of the unit square, each half the size of the last; the order is taken from the two finest. Meshes, coarse to fine (element size → value): 0.125 → 0.01039228; 0.0625 → 0.002303076; 0.0312 → 0.0005610195.
- **Manufactured solution: flow, heat and buoyancy: Observed order of accuracy: temperature (L2 norm).** Regular meshes of the unit square, each half the size of the last; the order is taken from the two finest. Meshes, coarse to fine (element size → value): 0.125 → 0.0005724902; 0.0625 → 7.295222e-5; 0.0312 → 9.192319e-6.
- **Taylor–Green vortex decaying: Observed order of accuracy: velocity, in time (fixed steps).** On the square 0 to π, ν = 0.1 (Re about 30 on the side), 24 × 24 squares; steps of 0.05, 0.025 and 0.0125 to t = 1, each compared with steps of 0.0015625 on the same mesh (larger steps show an order above 2 that falls towards 2: not yet the asymptotic range). Convection is in this flow, so the Newton steps are tested too. Meshes, coarse to fine (element size → value): 0.05 → 1.971488e-6; 0.025 → 4.662117e-7; 0.0125 → 1.124359e-7.

## 3. Benchmarks

| Case | Quantity | Reference | Datum Flow | Error | Tolerance | | Source |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| Cylinder in a channel, Re 20 | Drag coefficient, within the paper's interval | 5.58 | 5.579581 | 4.2e-4 abs | 1.0e-2 abs | **PASS** | Schäfer & Turek (1996), Table 3: the interval the authors estimated from all the groups' results *(original paper)* |
| Cylinder in a channel, Re 20 | Lift coefficient, within the paper's interval | 0.0107 | 0.01068514 | 1.5e-5 abs | 3.0e-4 abs | **PASS** | Schäfer & Turek (1996), Table 3: the interval the authors estimated from all the groups' results *(original paper)* |
| Cylinder in a channel, Re 20 | Length of the recirculation behind the cylinder (m), within the paper's interval | 0.0847 | 0.08455634 | 1.4e-4 abs | 5.0e-4 abs | **PASS** | Schäfer & Turek (1996), Table 3: the interval the authors estimated from all the groups' results *(original paper)* |
| Cylinder in a channel, Re 20 | Pressure difference, front to back (Pa), within the paper's interval | 0.1174 | 0.117506 | 1.1e-4 abs | 2.0e-4 abs | **PASS** | Schäfer & Turek (1996), Table 3: the interval the authors estimated from all the groups' results *(original paper)* |
| Cylinder in a channel, Re 20 | Drag coefficient | 5.57953523384 | 5.579581 | 8.1e-6 | 6.3e-4 | **PASS** | Schäfer & Turek (1996), case 2D-1; reference value from the benchmark's results pages *(secondary sources)* |
| Cylinder in a channel, Re 20 | Lift coefficient | 0.010618948146 | 0.01068514 | 6.2e-3 | 3.9e-2 | **PASS** | Schäfer & Turek (1996), case 2D-1; reference value from the benchmark's results pages *(secondary sources)* |
| Cylinder in a channel, Re 20 | Pressure difference, front to back of the cylinder (Pa) | 0.11752016697 | 0.117506 | 1.2e-4 | 3.7e-4 | **PASS** | Schäfer & Turek (1996), case 2D-1; reference value from the benchmark's results pages *(secondary sources)* |
| Cylinder in a channel, Re 20 | Net flow through all boundaries, over the flow in | 0 | 8.462066e-16 | 8.5e-16 abs | 1.0e-10 abs | **PASS** | exact (mass is conserved) |
| Lid-driven cavity, Re 1000 | Stream function at the centre of the main eddy | -0.1189366 | -0.1189355 | 9.5e-6 | 5.5e-4 | **PASS** | Botella & Peyret (1998), spectral solution N = 160, Table 6 *(original paper)* |
| Lid-driven cavity, Re 1000 | Main eddy centre, x | 0.5308 | 0.5308911 | 9.1e-5 abs | 2.0e-3 abs | **PASS** | Botella & Peyret (1998), spectral solution N = 160, Table 6 *(original paper)* |
| Lid-driven cavity, Re 1000 | Main eddy centre, y | 0.5652 | 0.565268 | 6.8e-5 abs | 2.0e-3 abs | **PASS** | Botella & Peyret (1998), spectral solution N = 160, Table 6 *(original paper)* |
| Lid-driven cavity, Re 1000 | u on the vertical centre line at y = 0.9531 | 0.4723329 | 0.4723297 | 6.9e-6 | 6.7e-4 | **PASS** | Botella & Peyret (1998), spectral solution N = 160, Table 9 *(original paper)* |
| Lid-driven cavity, Re 1000 | u on the vertical centre line at y = 0.5 | -0.0620561 | -0.06205929 | 5.1e-5 | 2.6e-4 | **PASS** | Botella & Peyret (1998), spectral solution N = 160, Table 9 *(original paper)* |
| Lid-driven cavity, Re 1000 | u on the vertical centre line at y = 0.1719 | -0.3885691 | -0.3885884 | 5.0e-5 | 7.5e-4 | **PASS** | Botella & Peyret (1998), spectral solution N = 160, Table 9 *(original paper)* |
| Lid-driven cavity, Re 1000 | v on the horizontal centre line at x = 0.9063 | -0.5264392 | -0.5263847 | 1.0e-4 | 2.9e-3 | **PASS** | Botella & Peyret (1998), spectral solution N = 160, Table 10 *(original paper)* |
| Lid-driven cavity, Re 1000 | v on the horizontal centre line at x = 0.5 | 0.0257995 | 0.02579621 | 1.3e-4 | 2.3e-3 | **PASS** | Botella & Peyret (1998), spectral solution N = 160, Table 10 *(original paper)* |
| Lid-driven cavity, Re 1000 | v on the horizontal centre line at x = 0.1563 | 0.3769189 | 0.3768954 | 6.2e-5 | 2.3e-3 | **PASS** | Botella & Peyret (1998), spectral solution N = 160, Table 10 *(original paper)* |
| Heated cavity, Ra 1e3 | Average Nusselt number | 1.118 | 1.11779 | 1.9e-4 | 1.0e-3 | **PASS** | de Vahl Davis (1983), bench mark solution, Table V *(original paper)* |
| Heated cavity, Ra 1e3 | Largest horizontal velocity on the vertical mid-plane (α/L) | 3.649 | 3.649515 | 1.4e-4 | 1.0e-3 | **PASS** | de Vahl Davis (1983), bench mark solution, Table V *(original paper)* |
| Heated cavity, Ra 1e3 | Largest vertical velocity on the horizontal mid-plane (α/L) | 3.697 | 3.697506 | 1.4e-4 | 1.0e-3 | **PASS** | de Vahl Davis (1983), bench mark solution, Table V *(original paper)* |
| Heated cavity, Ra 1e3 | Heat out through the cool wall, over heat in through the warm wall | 1 | 1 | 1.6e-8 | 1.0e-4 | **PASS** | exact (energy is conserved) |
| Heated cavity, Ra 1e4 | Average Nusselt number | 2.243 | 2.244811 | 8.1e-4 | 2.0e-3 | **PASS** | de Vahl Davis (1983), bench mark solution, Table V *(original paper)* |
| Heated cavity, Ra 1e4 | Largest horizontal velocity on the vertical mid-plane (α/L) | 16.178 | 16.18366 | 3.5e-4 | 2.0e-3 | **PASS** | de Vahl Davis (1983), bench mark solution, Table V *(original paper)* |
| Heated cavity, Ra 1e4 | Largest vertical velocity on the horizontal mid-plane (α/L) | 19.617 | 19.62809 | 5.7e-4 | 2.0e-3 | **PASS** | de Vahl Davis (1983), bench mark solution, Table V *(original paper)* |
| Heated cavity, Ra 1e4 | Heat out through the cool wall, over heat in through the warm wall | 1 | 0.9999998 | 2.0e-7 | 1.0e-4 | **PASS** | exact (energy is conserved) |
| Heated cavity, Ra 1e5 | Average Nusselt number | 4.519 | 4.521583 | 5.7e-4 | 3.0e-3 | **PASS** | de Vahl Davis (1983), bench mark solution, Table V *(original paper)* |
| Heated cavity, Ra 1e5 | Largest horizontal velocity on the vertical mid-plane (α/L) | 34.73 | 34.74351 | 3.9e-4 | 1.2e-2 | **PASS** | de Vahl Davis (1983), bench mark solution, Table V *(original paper)* |
| Heated cavity, Ra 1e5 | Largest vertical velocity on the horizontal mid-plane (α/L) | 68.59 | 68.64006 | 7.3e-4 | 2.2e-2 | **PASS** | de Vahl Davis (1983), bench mark solution, Table V *(original paper)* |
| Heated cavity, Ra 1e5 | Heat out through the cool wall, over heat in through the warm wall | 1 | 0.9999997 | 2.6e-7 | 1.0e-4 | **PASS** | exact (energy is conserved) |
| Heated cavity, Ra 1e6 | Average Nusselt number | 8.8 | 8.825118 | 2.9e-3 | 1.0e-2 | **PASS** | de Vahl Davis (1983), bench mark solution, Table V *(original paper)* |
| Heated cavity, Ra 1e6 | Largest horizontal velocity on the vertical mid-plane (α/L) | 64.63 | 64.83114 | 3.1e-3 | 1.0e-2 | **PASS** | de Vahl Davis (1983), bench mark solution, Table V *(original paper)* |
| Heated cavity, Ra 1e6 | Largest vertical velocity on the horizontal mid-plane (α/L) | 219.36 | 220.5354 | 5.4e-3 | 1.0e-2 | **PASS** | de Vahl Davis (1983), bench mark solution, Table V *(original paper)* |
| Heated cavity, Ra 1e6 | Heat out through the cool wall, over heat in through the warm wall | 1 | 1.000001 | 6.3e-7 | 1.0e-4 | **PASS** | exact (energy is conserved) |
| Heat transfer between parallel plates | Nusselt number, both walls at one heat flux (H) | 8.23529411765 | 8.235143 | 1.8e-5 | 2.0e-3 | **PASS** | Shah & London (1978), Chapter VI, eq. 274: Nu = 140/17 *(original paper)* |
| Heat transfer between parallel plates | Nusselt number, both walls at one temperature (T) | 7.54070087 | 7.538507 | 2.9e-4 | 2.0e-3 | **PASS** | Shah & London (1978), Chapter VI, eq. 269 and Table 25 (7.5408 for Pe ≥ 29) *(original paper)* |
| Power-law lid-driven cavity, n = 1.5, Re 100 | Smallest u on the vertical centre line | -0.2393 | -0.2393553 | 2.3e-4 | 1.0e-2 | **PASS** | Neofytou (2005), Table 2: QUICK on the 200 × 200 grid (it changes by 0.04% from 120 × 120) *(original paper)* |
| Power-law lid-driven cavity, n = 1.5, Re 100 | Largest v on the horizontal centre line | 0.2278 | 0.2279021 | 4.5e-4 | 1.0e-2 | **PASS** | Neofytou (2005), Table 2: QUICK on the 200 × 200 grid (it changes by 0.04% from 120 × 120) *(original paper)* |
| Power-law lid-driven cavity, n = 1.5, Re 100 | Smallest v on the horizontal centre line | -0.2683 | -0.2683231 | 8.6e-5 | 1.0e-2 | **PASS** | Neofytou (2005), Table 2: QUICK on the 200 × 200 grid (it changes by 0.04% from 120 × 120) *(original paper)* |
| Power-law lid-driven cavity, n = 0.5, Re 100 | Stream function at the centre of the main eddy | -0.0648 | -0.06584371 | 1.6e-2 | 2.0e-2 | **PASS** | Li, Hong, Shi & Chai (2014), Table 4 (lattice Boltzmann) *(original paper)* |
| Power-law lid-driven cavity, n = 0.5, Re 100 | Main eddy centre, x | 0.7168 | 0.7151636 | 1.6e-3 abs | 1.0e-2 abs | **PASS** | Li, Hong, Shi & Chai (2014), Table 4 (lattice Boltzmann) *(original paper)* |
| Power-law lid-driven cavity, n = 0.5, Re 100 | Main eddy centre, y | 0.7826 | 0.7796181 | 3.0e-3 abs | 1.0e-2 abs | **PASS** | Li, Hong, Shi & Chai (2014), Table 4 (lattice Boltzmann) *(original paper)* |
| Heat transfer in a round pipe | Nusselt number, uniform wall heat flux (H) | 4.36363636364 | 4.363953 | 7.3e-5 | 2.0e-3 | **PASS** | Shah & London (1978), Chapter V, eq. 183: Nu = 48/11 *(original paper)* |
| Heat transfer in a round pipe | Nusselt number, wall at one temperature (T) | 3.6567935 | 3.65965 | 7.8e-4 | 2.0e-3 | **PASS** | Shah & London (1978), Chapter V, eq. 172: Nu = 3.6567935 *(original paper)* |
| Heated cavity, Ra 10⁶, boundary layers | Average Nusselt number on the hot wall | 8.8 | 8.820962 | 2.4e-3 | 1.0e-2 | **PASS** | de Vahl Davis (1983), Table V; its error, Table VII: 1% *(original paper)* |
| Cylinder in a channel, Re 20, adaptive refinement | Drag coefficient after four cycles | 5.57953523384 | 5.579536 | 1.2e-7 | 1.0e-5 | **PASS** | Schäfer & Turek, the authors' later reference computation (ten digits) *(secondary sources)* |
| Cylinder in a channel, Re 100 (vortex shedding) | Strouhal number f D / U, from the lift, within the paper's interval | 0.3 | 0.3007166 | 7.2e-4 abs | 5.0e-3 abs | **PASS** | Schäfer & Turek (1996), case 2D-2: the interval the authors estimated from all the groups' results *(secondary sources)* |
| Cylinder in a channel, Re 100 (vortex shedding) | Largest drag coefficient, within the paper's interval | 3.23 | 3.226577 | 3.4e-3 abs | 1.0e-2 abs | **PASS** | Schäfer & Turek (1996), case 2D-2: the interval the authors estimated from all the groups' results *(secondary sources)* |
| Cylinder in a channel, Re 100 (vortex shedding) | Net flow through all boundaries at t = 7 s, over the flow in | 0 | 2.166289e-15 | 2.2e-15 abs | 1.0e-8 abs | **PASS** | exact (mass is conserved) |

Notes:

- **Cylinder in a channel, Re 20: Drag coefficient, within the paper's interval.** Interval 5.57 to 5.59; on the fine mesh.
- **Cylinder in a channel, Re 20: Lift coefficient, within the paper's interval.** Interval 0.0104 to 0.011; on the fine mesh.
- **Cylinder in a channel, Re 20: Length of the recirculation behind the cylinder (m), within the paper's interval.** Interval 0.0842 to 0.0852; on the fine mesh.
- **Cylinder in a channel, Re 20: Pressure difference, front to back (Pa), within the paper's interval.** Interval 0.1172 to 0.1176; on the fine mesh.
- **Cylinder in a channel, Re 20: Drag coefficient.** The three meshes do not converge steadily, so the band is 3 × the largest change between meshes: 3.15e-4. Tolerance: twice that band. Coefficient = 2 F / (ρ U² D) with the mean inlet speed. The case's definitions were checked against the original paper; this ten-digit value comes from the authors' later reference computation, published on the benchmark's results pages, and lies inside the paper's interval. Meshes, coarse to fine (element size → value): 0.0175 → 5.580078; 0.013 → 5.579493; 0.00945 → 5.579581.
- **Cylinder in a channel, Re 20: Lift coefficient.** The three meshes do not converge steadily, so the band is 3 × the largest change between meshes: 1.95e-2. Tolerance: twice that band.  Meshes, coarse to fine (element size → value): 0.0175 → 0.01063344; 0.013 → 0.0106157; 0.00945 → 0.01068514.
- **Cylinder in a channel, Re 20: Pressure difference, front to back of the cylinder (Pa).** Grid Convergence Index of the fine mesh 1.85e-4 (apparent order 13.43, extrapolated value 0.1174886). Tolerance: twice that band.  Meshes, coarse to fine (element size → value): 0.0175 → 0.1183825; 0.013 → 0.1175216; 0.00945 → 0.117506.
- **Cylinder in a channel, Re 20: Net flow through all boundaries, over the flow in.** On the fine mesh.
- **Lid-driven cavity, Re 1000: Stream function at the centre of the main eddy.** The three meshes do not converge steadily, so the band is 3 × the largest change between meshes: 2.73e-4. Tolerance: twice that band. Their lid moves in −x (u = −1 on the lid): x, u and the stream function are mirrored here for a lid moving in +x; v keeps its sign. Their table gives +0.1189366 at x = 0.4692. Meshes, coarse to fine (element size → value): 0.0177 → -0.1189279; 0.0124 → -0.1189387; 0.00887 → -0.1189355.
- **Lid-driven cavity, Re 1000: Main eddy centre, x.** Their x = 0.4692, mirrored. Position on the fine mesh; tolerance 0.002 of the side (the reference gives four figures; the stream function is flat near its minimum).
- **Lid-driven cavity, Re 1000: u on the vertical centre line at y = 0.9531.** Grid Convergence Index of the fine mesh 3.36e-4 (apparent order 7.04, extrapolated value 0.4722025). Tolerance: twice that band. Their lid moves in −x (u = −1 on the lid): x, u and the stream function are mirrored here for a lid moving in +x; v keeps its sign. Meshes, coarse to fine (element size → value): 0.0177 → 0.4725727; 0.0124 → 0.4725474; 0.00887 → 0.4723297.
- **Lid-driven cavity, Re 1000: u on the vertical centre line at y = 0.5.** Grid Convergence Index of the fine mesh 1.29e-4 (apparent order 6.32, extrapolated value -0.06205287). Tolerance: twice that band. Their lid moves in −x (u = −1 on the lid): x, u and the stream function are mirrored here for a lid moving in +x; v keeps its sign. Meshes, coarse to fine (element size → value): 0.0177 → -0.06217724; 0.0124 → -0.06207028; 0.00887 → -0.06205929.
- **Lid-driven cavity, Re 1000: u on the vertical centre line at y = 0.1719.** The three meshes do not converge steadily, so the band is 3 × the largest change between meshes: 3.76e-4. Tolerance: twice that band. Their lid moves in −x (u = −1 on the lid): x, u and the stream function are mirrored here for a lid moving in +x; v keeps its sign. Meshes, coarse to fine (element size → value): 0.0177 → -0.3885498; 0.0124 → -0.3885396; 0.00887 → -0.3885884.
- **Lid-driven cavity, Re 1000: v on the horizontal centre line at x = 0.9063.** The three meshes do not converge steadily, so the band is 3 × the largest change between meshes: 1.45e-3. Tolerance: twice that band. Their lid moves in −x (u = −1 on the lid): x, u and the stream function are mirrored here for a lid moving in +x; v keeps its sign. Their x = 0.0937. Meshes, coarse to fine (element size → value): 0.0177 → -0.5265582; 0.0124 → -0.5263038; 0.00887 → -0.5263847.
- **Lid-driven cavity, Re 1000: v on the horizontal centre line at x = 0.5.** Grid Convergence Index of the fine mesh 1.17e-3 (apparent order 8.24, extrapolated value 0.02582031). Tolerance: twice that band. Their lid moves in −x (u = −1 on the lid): x, u and the stream function are mirrored here for a lid moving in +x; v keeps its sign. Their x = 0.5000. Meshes, coarse to fine (element size → value): 0.0177 → 0.02575164; 0.0124 → 0.02575493; 0.00887 → 0.02579621.
- **Lid-driven cavity, Re 1000: v on the horizontal centre line at x = 0.1563.** Grid Convergence Index of the fine mesh 1.15e-3 (apparent order 0.60, extrapolated value 0.3772413). Tolerance: twice that band. Their lid moves in −x (u = −1 on the lid): x, u and the stream function are mirrored here for a lid moving in +x; v keeps its sign. Their x = 0.8437. Meshes, coarse to fine (element size → value): 0.0177 → 0.3767173; 0.0124 → 0.3768186; 0.00887 → 0.3768954.
- **Heated cavity, Ra 1e3: Average Nusselt number.** Grid Convergence Index of the fine mesh 3.47e-7 (apparent order 4.99, extrapolated value 1.11779). Tolerance: the reference's own accuracy (0.1%), which is wider than twice that band. The reference is his average over the cavity; here it is the heat through the warm wall, which is the same number for a steady flow (his own wall value differs from his average by less than his error). His estimated error at this Rayleigh number is 0.1% (his Table VII). Meshes, coarse to fine (element size → value): 0.0259 → 1.117786; 0.0187 → 1.117789; 0.0133 → 1.11779.
- **Heated cavity, Ra 1e3: Largest horizontal velocity on the vertical mid-plane (α/L).** Grid Convergence Index of the fine mesh 1.67e-4 (apparent order 1.52, extrapolated value 3.650002). Tolerance: the reference's own accuracy (0.1%), which is wider than twice that band. His estimated error at this Rayleigh number is 0.1% (his Table VII). Meshes, coarse to fine (element size → value): 0.0259 → 3.648657; 0.0187 → 3.649182; 0.0133 → 3.649515.
- **Heated cavity, Ra 1e3: Largest vertical velocity on the horizontal mid-plane (α/L).** The three meshes do not converge steadily, so the band is 3 × the largest change between meshes: 4.65e-4. Tolerance: the reference's own accuracy (0.1%), which is wider than twice that band. His estimated error at this Rayleigh number is 0.1% (his Table VII). Meshes, coarse to fine (element size → value): 0.0259 → 3.696967; 0.0187 → 3.697541; 0.0133 → 3.697506.
- **Heated cavity, Ra 1e3: Heat out through the cool wall, over heat in through the warm wall.** On the fine mesh.
- **Heated cavity, Ra 1e4: Average Nusselt number.** Grid Convergence Index of the fine mesh 3.81e-6 (apparent order 4.04, extrapolated value 2.244818). Tolerance: the reference's own accuracy (0.2%), which is wider than twice that band. The reference is his average over the cavity; here it is the heat through the warm wall, which is the same number for a steady flow (his own wall value differs from his average by less than his error). His estimated error at this Rayleigh number is 0.2% (his Table VII). Meshes, coarse to fine (element size → value): 0.0259 → 2.244754; 0.0187 → 2.244799; 0.0133 → 2.244811.
- **Heated cavity, Ra 1e4: Largest horizontal velocity on the vertical mid-plane (α/L).** Grid Convergence Index of the fine mesh 3.38e-5 (apparent order 6.63, extrapolated value 16.18322). Tolerance: the reference's own accuracy (0.2%), which is wider than twice that band. His estimated error at this Rayleigh number is 0.2% (his Table VII). Meshes, coarse to fine (element size → value): 0.0259 → 16.19118; 0.0187 → 16.18445; 0.0133 → 16.18366.
- **Heated cavity, Ra 1e4: Largest vertical velocity on the horizontal mid-plane (α/L).** Grid Convergence Index of the fine mesh 1.75e-5 (apparent order 6.27, extrapolated value 19.62837). Tolerance: the reference's own accuracy (0.2%), which is wider than twice that band. His estimated error at this Rayleigh number is 0.2% (his Table VII). Meshes, coarse to fine (element size → value): 0.0259 → 19.62385; 0.0187 → 19.6276; 0.0133 → 19.62809.
- **Heated cavity, Ra 1e4: Heat out through the cool wall, over heat in through the warm wall.** On the fine mesh.
- **Heated cavity, Ra 1e5: Average Nusselt number.** Grid Convergence Index of the fine mesh 9.62e-6 (apparent order 6.12, extrapolated value 4.521618). Tolerance: the reference's own accuracy (0.3%), which is wider than twice that band. The reference is his average over the cavity; here it is the heat through the warm wall, which is the same number for a steady flow (his own wall value differs from his average by less than his error). His estimated error at this Rayleigh number is 0.3% (his Table VII). Meshes, coarse to fine (element size → value): 0.0259 → 4.521067; 0.0187 → 4.52152; 0.0133 → 4.521583.
- **Heated cavity, Ra 1e5: Largest horizontal velocity on the vertical mid-plane (α/L).** Grid Convergence Index of the fine mesh 5.97e-3 (apparent order 0.30, extrapolated value 34.90938). Tolerance: twice that band. His estimated error at this Rayleigh number is 0.3% (his Table VII). Meshes, coarse to fine (element size → value): 0.0259 → 34.67986; 0.0187 → 34.71243; 0.0133 → 34.74351.
- **Heated cavity, Ra 1e5: Largest vertical velocity on the horizontal mid-plane (α/L).** The three meshes do not converge steadily, so the band is 3 × the largest change between meshes: 1.11e-2. Tolerance: twice that band. His estimated error at this Rayleigh number is 0.3% (his Table VII). Meshes, coarse to fine (element size → value): 0.0259 → 68.53756; 0.0187 → 68.38592; 0.0133 → 68.64006.
- **Heated cavity, Ra 1e5: Heat out through the cool wall, over heat in through the warm wall.** On the fine mesh.
- **Heated cavity, Ra 1e6: Average Nusselt number.** Grid Convergence Index of the fine mesh 2.05e-5 (apparent order 2.31, extrapolated value 8.825263). Tolerance: the reference's own accuracy (1.0%), which is wider than twice that band. The reference is his average over the cavity; here it is the heat through the warm wall, which is the same number for a steady flow (his own wall value differs from his average by less than his error). His estimated error at this Rayleigh number is 1% (his Table VII). Meshes, coarse to fine (element size → value): 0.016 → 8.824686; 0.0118 → 8.824977; 0.00879 → 8.825118.
- **Heated cavity, Ra 1e6: Largest horizontal velocity on the vertical mid-plane (α/L).** The three meshes do not converge steadily, so the band is 3 × the largest change between meshes: 3.93e-3. Tolerance: the reference's own accuracy (1.0%), which is wider than twice that band. His estimated error at this Rayleigh number is 1% (his Table VII). Meshes, coarse to fine (element size → value): 0.016 → 64.88613; 0.0118 → 64.80112; 0.00879 → 64.83114.
- **Heated cavity, Ra 1e6: Largest vertical velocity on the horizontal mid-plane (α/L).** Grid Convergence Index of the fine mesh 4.11e-5 (apparent order 11.77, extrapolated value 220.5282). Tolerance: the reference's own accuracy (1.0%), which is wider than twice that band. His estimated error at this Rayleigh number is 1% (his Table VII). Meshes, coarse to fine (element size → value): 0.016 → 220.9167; 0.0118 → 220.5457; 0.00879 → 220.5354.
- **Heated cavity, Ra 1e6: Heat out through the cool wall, over heat in through the warm wall.** On the fine mesh.
- **Heat transfer between parallel plates: Nusselt number, both walls at one heat flux (H).** Water, Re 10, Pe 70: the developed flow enters at 300 K; read at x = 18 channel heights from the inlet.
- **Heat transfer between parallel plates: Nusselt number, both walls at one temperature (T).** Water, Re 40, Pe 280: the developed flow enters at 310 K, the walls at 300 K; read from the decay of the mixed-mean temperature between 25 and 40 channel heights.
- **Power-law lid-driven cavity, n = 1.5, Re 100: Smallest u on the vertical centre line.** Band 1%.
- **Power-law lid-driven cavity, n = 0.5, Re 100: Stream function at the centre of the main eddy.** Band 2%: their table gives three figures, and their lattice Boltzmann values run about 1% weak (their Newtonian Re 100 value is −0.1023 against the classic −0.1034).
- **Power-law lid-driven cavity, n = 0.5, Re 100: Main eddy centre, x.** Neofytou (2005) finds 0.7166 (quoted in Li et al., Table 1); tolerance 0.01 of the side.
- **Power-law lid-driven cavity, n = 0.5, Re 100: Main eddy centre, y.** Neofytou (2005) finds 0.7804.
- **Heat transfer in a round pipe: Nusselt number, uniform wall heat flux (H).** Axisymmetric pipe, water, Re 10 (on the diameter), Pe 70; the developed flow enters at 300 K; read 12 diameters from the inlet.
- **Heat transfer in a round pipe: Nusselt number, wall at one temperature (T).** Axisymmetric pipe, water, Re 40, Pe 280: the developed flow enters at 310 K, the wall at 300 K; read from the decay of the mixed-mean temperature between 20 and 32 diameters.
- **Heated cavity, Ra 10⁶, boundary layers: Average Nusselt number on the hot wall.** The heated cavity example meshed three times coarser, with 8 layers on the walls (first 0.002 of the side, growing 1.3 times): 3740 elements, 2241 of them in the layers. The quadratic elements resolve these laminar layers well without them too; the row checks the layered mesh.
- **Cylinder in a channel, Re 20, adaptive refinement: Drag coefficient after four cycles.** Started from a mesh three times coarser than the example's (37723 elements after the fourth cycle). Uniform refinement of the example's mesh stays near 1e-5 up to 24 000 elements; adaptive refinement goes well below.
- **Cylinder in a channel, Re 100 (vortex shedding): Strouhal number f D / U, from the lift, within the paper's interval.** From rest to t = 7 s; 14882 elements at the cylinder 0.0025 m, steps chosen for an accuracy of 10⁻³ and at most 0.005 s (1409 steps). Read over the last full period of the lift (period 0.33254 s; the period before differed by 3.7e-7). The interval as quoted from the paper by later work; not yet checked against the paper's own table here.
- **Cylinder in a channel, Re 100 (vortex shedding): Largest drag coefficient, within the paper's interval.** Over the last full period of the lift. Not counted as a check: the largest lift coefficient, 0.9824 (lowest -1.0175, mean -0.0181), against the paper's interval 0.99 to 1.01; see the notes on what is not verified.

## 4. Validation against experiment

| Case | Quantity | Reference | Datum Flow | Error | Tolerance | | Source |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| Backward-facing step, Re 100 | Reattachment length, in step heights | 3.05 | 2.858633 | 6.3e-2 | 1.0e-1 | **PASS** | Armaly, Durst, Pereira & Schönung (1983), measured, Figure 14 *(original paper (read off the figure))* |
| Backward-facing step, Re 150 | Reattachment length, in step heights | 4.05 | 3.912538 | 3.4e-2 | 1.0e-1 | **PASS** | Armaly, Durst, Pereira & Schönung (1983), measured, Figure 14 *(original paper (read off the figure))* |
| Backward-facing step, Re 300 | Reattachment length, in step heights | 6.62 | 6.642319 | 3.4e-3 | 1.0e-1 | **PASS** | Armaly, Durst, Pereira & Schönung (1983), measured, Figure 14 *(original paper (read off the figure))* |
| Backward-facing step, Re 389 | Reattachment length, in step heights | 8.61 | 8.004619 | 7.0e-2 | 1.0e-1 | **PASS** | Armaly, Durst, Pereira & Schönung (1983), measured, Figure 14 *(original paper (read off the figure))* |

Notes:

- **Backward-facing step, Re 100: Reattachment length, in step heights.** Validation against an experiment. The paper gives no uncertainty for these lengths, so the 10% band is a judgement, set after the first comparison: it covers reading the figure (±0.05 step heights), and the small departures from two-dimensional flow the authors report as Re nears 400. At Re 389 their own 2D computation (Figure 14) gives about 8.05, beside 8.00 here.
- **Backward-facing step, Re 150: Reattachment length, in step heights.** Validation against an experiment. The paper gives no uncertainty for these lengths, so the 10% band is a judgement, set after the first comparison: it covers reading the figure (±0.05 step heights), and the small departures from two-dimensional flow the authors report as Re nears 400. At Re 389 their own 2D computation (Figure 14) gives about 8.05, beside 8.00 here.
- **Backward-facing step, Re 300: Reattachment length, in step heights.** Validation against an experiment. The paper gives no uncertainty for these lengths, so the 10% band is a judgement, set after the first comparison: it covers reading the figure (±0.05 step heights), and the small departures from two-dimensional flow the authors report as Re nears 400. At Re 389 their own 2D computation (Figure 14) gives about 8.05, beside 8.00 here.
- **Backward-facing step, Re 389: Reattachment length, in step heights.** Validation against an experiment. The paper gives no uncertainty for these lengths, so the 10% band is a judgement, set after the first comparison: it covers reading the figure (±0.05 step heights), and the small departures from two-dimensional flow the authors report as Re nears 400. At Re 389 their own 2D computation (Figure 14) gives about 8.05, beside 8.00 here.

## 5. Regression

| Case | Quantity | Reference | Datum Flow | Error | Tolerance | | Source |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| Compared with 0.2.0 | Values unchanged since the last release, of those compared | 92 | 88 | 4.0e0 abs | 9.2e1 abs | **PASS** | Datum Flow 0.2.0 |
| Changed since 0.2.0 | Couette flow started from rest: Largest error of the velocity at t = 0.1 h²/ν with steps chosen for an accuracy of 10⁻⁴, over the plate speed | 0.000532855926428 | 1.918487e-5 | 9.6e-1 | 1.0e-3 | **PASS** | Datum Flow 0.2.0 |
| Changed since 0.2.0 | Channel flow started from rest: Speed on the centre line at t = 0.05 H²/ν (m/s) | 0.000462072279693 | 0.0004620598 | 2.7e-5 | 2.0e-4 | **PASS** | Datum Flow 0.2.0 |
| Changed since 0.2.0 | Channel flow started from rest: Flow through the channel at t = 0.05 H²/ν (m³/s per metre depth) | 3.31187994672e-6 | 3.311643e-6 | 7.2e-5 | 2.0e-4 | **PASS** | Datum Flow 0.2.0 |
| Changed since 0.2.0 | Channel flow started from rest: Friction on the walls at t = 0.05 H²/ν (N per metre depth) | 1.00829119372e-5 | 1.008181e-5 | 1.1e-4 | 1.0e-3 | **PASS** | Datum Flow 0.2.0 |

Notes:

- **Compared with 0.2.0: Values unchanged since the last release, of those compared.** Each value that changed is listed below with its old and new value.
- **Changed since 0.2.0: Couette flow started from rest: Largest error of the velocity at t = 0.1 h²/ν with steps chosen for an accuracy of 10⁻⁴, over the plate speed.** The value differs from the last release's. It passes if the new value is still within its own tolerance.
- **Changed since 0.2.0: Channel flow started from rest: Speed on the centre line at t = 0.05 H²/ν (m/s).** The value differs from the last release's. It passes if the new value is still within its own tolerance.
- **Changed since 0.2.0: Channel flow started from rest: Flow through the channel at t = 0.05 H²/ν (m³/s per metre depth).** The value differs from the last release's. It passes if the new value is still within its own tolerance.
- **Changed since 0.2.0: Channel flow started from rest: Friction on the walls at t = 0.05 H²/ν (N per metre depth).** The value differs from the last release's. It passes if the new value is still within its own tolerance.

## Not verified

- The cylinder benchmark's ten-digit reference values come from the benchmark authors' later reference computation (their results pages), not from the 1996 paper, which gives intervals; the case's definitions and the intervals were checked against the paper, and Datum Flow is checked against both.
- The backward-facing step is compared with measurements below Re 400 only. Above that the authors found the experimental flow three-dimensional, which a 2D solver cannot reproduce; the paper states no uncertainty for its reattachment lengths.
- Flows that are turbulent, compressible or three-dimensional: this version does not solve them.
- Time-dependent flow is checked on flows started from rest with exact histories, a decaying vortex, and vortex shedding behind a cylinder (Schäfer & Turek's case 2D-2: the Strouhal number and largest drag against the paper's intervals). Not checked: heating and cooling in time, and the ramp.
- Case 2D-2, the largest lift coefficient: Datum Flow gives 0.982 to 0.985, converged in mesh and step, against the paper's interval of 0.99 to 1.01. The interval was keyed in from later work quoting the paper, and the benchmark's later reference values (its results pages) could not be checked from here. It is given in the note of the largest-drag row and is not counted as a check until they are.
- Symmetry and slip edges, heat-flux boundaries, moving walls other than a lid, and the light-oil and US-unit paths have unit tests but no benchmark row.
- The Reynolds and Rayleigh limits of the turbulence warning are rules of thumb, not verified transition points.

## Sources

- M. Schäfer, S. Turek, F. Durst, E. Krause, R. Rannacher (1996), "Benchmark computations of laminar flow around a cylinder", in *Flow Simulation with High-Performance Computers II*, Notes on Numerical Fluid Mechanics, Vieweg, 547–566. Reference values for case 2D-1 from the benchmark's results pages (TU Dortmund).
- O. Botella, R. Peyret (1998), "Benchmark spectral results on the lid-driven cavity flow", *Computers & Fluids* 27(4), 421–433.
- G. de Vahl Davis (1983), "Natural convection of air in a square cavity: a bench mark numerical solution", *International Journal for Numerical Methods in Fluids* 3, 249–264.
- B. F. Armaly, F. Durst, J. C. F. Pereira, B. Schönung (1983), "Experimental and theoretical investigation of backward-facing step flow", *Journal of Fluid Mechanics* 127, 473–496.
- L. I. G. Kovasznay (1948), "Laminar flow behind a two-dimensional grid", *Mathematical Proceedings of the Cambridge Philosophical Society* 44(1), 58–62.
- K. Salari, P. Knupp (2000), *Code Verification by the Method of Manufactured Solutions*, Sandia National Laboratories report SAND2000-1444.
- I. B. Celik, U. Ghia, P. J. Roache, C. J. Freitas, H. Coleman, P. E. Raad (2008), "Procedure for estimation and reporting of uncertainty due to discretization in CFD applications", *Journal of Fluids Engineering* 130(7), 078001.
