#![no_main]
//! Fuzz target for the BPMN (Business Process Model and Notation) parser.
//! Feeds arbitrary bytes to `abe_backend_bpmn::parse_bpmn` and asserts the
//! parser never panics — it must return a graceful `Err` instead.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &[u8]| {
    let content = String::from_utf8_lossy(input);
    let _ = abe_backend_bpmn::parse_bpmn(&content);
});
