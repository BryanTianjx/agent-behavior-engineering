#![no_main]
//! Fuzz target for the SDL (Specification and Description Language) parser.
//! Feeds arbitrary bytes to `abe_backend_sdl::parse_sdl` and asserts the
//! parser never panics — it must return a graceful `Err` instead.

use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &[u8]| {
    let content = String::from_utf8_lossy(input);
    let _ = abe_backend_sdl::parse_sdl(&content);
});
