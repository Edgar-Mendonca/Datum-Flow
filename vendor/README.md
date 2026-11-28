# Third-party code kept in the repository

| Folder | What | Licence | From |
| --- | --- | --- | --- |
| `solidcraft/crates/sketch` | SolidCraft's 2D sketch solver: points, curves, constraints, dimensions, closed-profile detection | MIT OR Apache-2.0 | Datum Mesh's `app/` (SolidCraft commit f8a98ee), 2026-11-28 |
| `solidcraft/assets/fonts/liberation-sans` | Liberation Sans, built into the sketch crate for sketch text | SIL Open Font Licence 1.1 (`OFL.txt`) | the same |
| `solidcraft/crates/geom` | SolidCraft's geometry foundation, which the sketch solver needs | MIT OR Apache-2.0 | the same |

They are libraries of Datum Flow, built from here, with their own small workspace (`solidcraft/Cargo.toml`) so they are not linted or tested as Flow's code. Local changes: the sketch crate's developer examples were left out.

Datum Flow's own layer over the solver is `crates/flow-sketch` (commands, undo, the view, the outline as shapes, boundaries following edges by name).
