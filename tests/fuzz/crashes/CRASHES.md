# Fuzz Crash Regression Fixtures (Issue #14 / ABE-011)

This directory stores crash regression fixtures recovered from fuzzing
MSC/SDL/BPMN parsers and other IR-consuming components. Each fixture is a
minimal input that triggered a crash; they are re-run as regression tests to
ensure the crash does not recur.

## Naming convention

`<component>-<sha256-of-input>.<ext>` where `component` is one of `msc`, `sdl`,
`bpmn`, `ir-parser`, `validator`, and `<ext>` is the input file extension.

## Adding a new fixture

1. Reproduce the crash with a minimal input file.
2. Copy the input to `crashes/<component>-<sha256>.<ext>`.
3. Add a regression test that feeds the fixture to the parser and asserts it
   no longer panics (returns a graceful error instead).
4. Record the crash summary in `CRASHES.md`.

## Crash log

| Fixture | Component | Crash summary | Fixed in |
| --- | --- | --- | --- |
| msc-parser-c063e3bb4cbd7f7ef1ba6b8891f841627ca3a93f7c0073e2d294285b963be911.msc | msc | Very long message name (>5000 bytes) | #51 |
| sdl-parser-3c960b75b9a14166d0ec18bd2f6932f6e29e2f6be1b55ab2c6a15496ddaa1cb7.sdl | sdl | Malformed transition with empty receiver | #51 |
| bpmn-parser-28f4c088c4f50d1697a3255e91dd4493815baa276c79558b395ad9d984878dc5.bpmn | bpmn | Minimal BPMN XML with task element | #51 |
| ir-parser-976690095d47a162dff38e5aebecd712941285b718465d0acf3a43aff6f4ab7d.json | ir-parser | Deeply nested JSON array (10000 levels) | #51 |
