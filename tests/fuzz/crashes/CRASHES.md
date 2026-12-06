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
| (none yet) | — | — | — |
