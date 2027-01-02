fn main() {
    println!(
        "{}",
        if std::env::args().any(|s| s == "--large") {
            sim_profile::large()
        } else {
            sim_profile::measure()
        }
    );
}
