fn main() {
    #[cfg(feature = "scaling")]
    println!("{}", target_profile::scaling());
    #[cfg(not(feature = "scaling"))]
    println!("{}", target_profile::measure());
}
