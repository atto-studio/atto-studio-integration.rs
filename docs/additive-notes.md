# Additive notes — atto-studio-integration

Date: 2026-12-20. Branch: `additive-tests-docs-2026-12-20`.

## What was added

- `tests/additive_contracts.rs` — new integration tests using only the public
  API, covering cases not exercised by `tests/integration.rs`:
  - Full platform-matrix round-trips and near-miss rejections; public limit
    constants.
  - Revision/pin boundaries (all-zero/all-`f` SHAs, 64/65-char components,
    path-like component names, `http` and control-character repositories).
  - Scenario validation boundaries (id/description/argv length and NUL).
  - `classify` boundaries: empty command for non-completed states, negative
    exit codes, detail length, artifact count and path shapes.
  - Numeric (not lexical) protocol-version comparison and `u32` overflow.
  - `build_report` sorting, Markdown escaping of `|`/backticks, and
    `MAX_PINS`/`MAX_RESULTS` limits.
  - `run_with_executor` fail-closed behaviour (invalid scenarios never reach
    the executor; revision mismatch and missing exit codes are rejected).
  - `run_builtin` for every `ScenarioKind`, including the failing negative
    control.
  - Fixture-bundle metadata preservation and a Windows-platform report
    (representation only — Windows execution is not claimed).
- `fixtures/additive/triple.atto` — a new Atto fixture following the exact
  syntax of `fixtures/atto/math.atto` (`use namespace`, private `fnc`,
  `pub fnc`, `return x + x + x;`). The additive test reads it and asserts its
  declarations and size bound. Note: the built-in `smoke_agent_fixture`
  still only checks `app.atto`/`math.atto`, so this fixture is validated by
  the additive test, not by the smoke runner.

No existing file was modified and no dependency was added.

## Remaining gaps

- Windows builds/tests are **NOT_EXECUTED** (no Windows runner configured);
  the Windows report in the additive tests only proves the platform value
  round-trips.
- Licensing is pending: there is no `LICENSE` file and public visibility is
  not a license grant.
- `publish = false` in `Cargo.toml`: the crate is not published to crates.io.
- Smoke scenarios exercise the qualification harness and fixtures, not the
  desktop IDE or real external backends; fixture pins in
  `fixtures/evidence/smoke.json` are placeholder SHAs.

## Future work

1. Extend `smoke_agent_fixture` (or a successor) to load and structurally
   check `fixtures/additive/*.atto` so new fixtures are exercised by the
   smoke runner, not only by unit-style tests.
2. Add a Windows CI runner and record real Windows evidence instead of
   `NOT_EXECUTED` for the platform matrix.
3. Ingest real CI results (instead of hand-written `EvidenceBundle`s) so
   `VERIFIED`/`FAILED`/`NOT_EXECUTED` reflects executed runs.
