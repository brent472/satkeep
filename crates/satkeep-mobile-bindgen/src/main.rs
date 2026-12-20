//! UniFFI's generator, at the version this workspace pins. It reads a built
//! `satkeep-mobile` and writes the Swift that calls it. A crate of its own so
//! that none of the generator's dependencies get into the phone's library.

fn main() {
    uniffi::uniffi_bindgen_main()
}
