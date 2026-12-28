//! Satochip's one condition for the code ported from pysatochip: this line in
//! each file that has any (this crate's README, "Where the code comes from").

const NOTICE: &str = "// Portions ported from pysatochip (https://github.com/Toporin/pysatochip), Copyright (c) Toporin / Satochip, used under the MIT licence with permission.";

#[test]
fn every_ported_file_starts_with_satochips_notice() {
    for (name, file) in [
        ("channel.rs", include_str!("../src/channel.rs")),
        ("response.rs", include_str!("../src/response.rs")),
        ("lib.rs", include_str!("../src/lib.rs")),
    ] {
        assert_eq!(file.lines().next(), Some(NOTICE), "{name}");
    }
}
