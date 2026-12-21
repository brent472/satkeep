//! Refuses to build if `getrandom_backend` is set, from anywhere Cargo reads
//! settings: RUSTFLAGS and its relatives, or any `.cargo/config.toml`. The
//! phone key's random bytes must come from the phone's own source
//! (docs/phone-key-lock.md, "Randomness"), and that setting is the only way
//! to make `getrandom` use another one. Cargo passes the build's settings to
//! this script, so it sees the setting wherever it came from.

fn main() {
    println!("cargo::rerun-if-env-changed=CARGO_CFG_GETRANDOM_BACKEND");
    if std::env::var_os("CARGO_CFG_GETRANDOM_BACKEND").is_some() {
        panic!("getrandom_backend is set: the phone key must use the phone's own random source");
    }
}
