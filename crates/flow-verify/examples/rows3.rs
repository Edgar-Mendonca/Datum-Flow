//! The full set's 3D rows (0.2.12), printed: the 3D-1Z cylinder and the 1 × 1 × 2 cavity (minutes;
//! run in release mode). The full suite (`the_full_suite_passes`, the report) runs them too.
fn main() {
    let t = std::time::Instant::now();
    let rows = flow_verify::flow3::full();
    for r in &rows {
        println!("{} | {} | {} | ref {} result {} err {:.3e} tol {:.3e} | {}", if r.pass { "PASS" } else { "FAIL" }, r.case, r.quantity, r.reference, r.result, r.error, r.tolerance, r.note);
    }
    println!("{} rows, {} fail, {:.0} s", rows.len(), rows.iter().filter(|r| !r.pass).count(), t.elapsed().as_secs_f64());
}
