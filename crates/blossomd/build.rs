// Neu bauen, wenn sich die Webapp ändert (auch wenn `web/dist` erst später entsteht).
fn main() {
    println!("cargo:rerun-if-changed=../../web/dist");
}
