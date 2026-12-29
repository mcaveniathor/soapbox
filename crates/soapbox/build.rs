//! `cfg(udp)`: joining by address is on, and this isn't a browser build, which
//! has no UDP.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(udp)");
    let browser = std::env::var("CARGO_CFG_TARGET_FAMILY").is_ok_and(|family| family.contains("wasm"));
    if std::env::var_os("CARGO_FEATURE_DIRECT_CONNECT").is_some() && !browser {
        println!("cargo::rustc-cfg=udp");
    }
}
