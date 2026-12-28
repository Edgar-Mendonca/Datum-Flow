//! Print the iterative-solver verification rows (0.2.9): `cargo run --release -p flow-verify --example linear_rows -- [quick|full]`.
fn main() {
    let full = std::env::args().nth(1).as_deref() == Some("full");
    let mut rows = flow_verify::linear::cavity_iterative(0.1);
    rows.extend(flow_verify::linear::heated_iterative());
    if full {
        rows.extend(flow_verify::linear::cavity_iterative(0.04));
        rows.extend(flow_verify::linear::cylinder_iterative());
        rows.extend(flow_verify::linear::iteration_table());
    }
    for c in rows {
        println!("{} | {} | {} | ref {} result {} err {:.2e} tol {:.1e} | {}", if c.pass { "PASS" } else { "FAIL" }, c.case, c.quantity, c.reference, c.result, c.error, c.tolerance, c.note);
    }
}
