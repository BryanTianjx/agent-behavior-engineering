#![no_main]
//! Fuzz target for the Canonical IR parser/deserializer.
//! Feeds arbitrary bytes to `abe-ir::CanonicalIrPackage::from_json` and asserts
//! the deserializer never panics — it must return a graceful `Err` instead.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &[u8]| {
    let content = String::from_utf8_lossy(input);
    let _ = abe_ir::CanonicalIrPackage::from_json(&content);
});
