# atto-studio-integration.rs

End-to-end qualification for [Atto Studio](https://github.com/atto-studio), a native Rust IDE and model-independent AI coding harness.

## Status

> Status: local hardened qualification evidence bookkeeping with explicit VERIFIED / FAILED / NOT_EXECUTED classification and smoke fixtures. Nothing is published; Linux CI passed on GitHub Actions; Windows and other non-host platforms are NOT_EXECUTED.

## Implementation status

- Component and integrator pins must be full 40-character lowercase Git SHAs; short SHAs, branches and tags are rejected.
- Raw result classification maps only completed exit-0 records with non-empty argv to `VERIFIED`; queued/skipped/cancelled/failed-to-start become `NOT_EXECUTED`, completed nonzero exits become `FAILED`.
- In-process smoke scenarios cover file/agent/terminal concurrency, incompatible protocol-version rejection and an unavailable-backend path.
- Deterministic Markdown report with pins, platform, commands, artifacts and separate NOT_EXECUTED totals.
- The earlier prototype's six-repository in-memory review scenario is superseded by this crate's self-contained smoke scenarios plus per-crate tests (`atto-studio.rs`, `atto-harness.rs`, `atto-agent.rs`, `atto-studio-protocol.rs`, `atto-studio-models.rs`, `atto-studio-sandbox.rs`); this crate has no Git dependencies and runs standalone.

## Build and test

Use a current stable Rust toolchain (verified with rustc/cargo 1.98.0):

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features
```

## Verification record

- Date: 2026-12-20
- Platform: macOS 26.6.2 arm64 (Apple Silicon)
- Toolchain: rustc 1.98.0 (88d9e12ae 2026-08-18), cargo 1.98.0 (797e8a9bc 2026-08-05)
- Implementation revision: `8f0945fc5bb1dce4ffcac5d9bf1e54e94f31947d` (this README status update is the following documentation-only commit)
- Source audit: no `LICENSE` file added (licensing pending); `#![forbid(unsafe_code)]`; crate lints deny `clippy::all` and `missing_docs`; shell-interpolation greps clean; `src` has no `unwrap`/`expect` (test code uses `expect` only in tests).
- Evidence labels: `VERIFIED` = command executed locally with the stated outcome; `FAILED` = executed and failed (none at final verification); `NOT_EXECUTED` = not run or not available.

| Check | Outcome |
| --- | --- |
| Formatting: `cargo fmt --all -- --check` | VERIFIED (pass) |
| Lints: `cargo clippy --all-targets --all-features -- -D warnings` | VERIFIED (pass) |
| Tests: `cargo test --all-targets --all-features` | VERIFIED (7 passed, 0 failed) |
| `attoc --check fixtures/atto/app.atto` | VERIFIED (passed) |
| `attoc --check fixtures/atto/math.atto` | NOT_EXECUTED standalone: module file has no `main()` entrypoint |
| GitHub Actions CI on `ubuntu-latest` | VERIFIED (run 50700521707 passed for revision `7ee997cf46e1062c381c21a1f1958db59b744e98`) |
| Windows builds/tests | NOT_EXECUTED (no Windows runner configured) |

## Known limitations and non-claims

- Smoke scenarios exercise the qualification harness and fixtures, not the desktop IDE application or real external backends.
- Fixture pins in `fixtures/evidence/smoke.json` are placeholder SHAs (such as `aaaa...` / `bbbb...`), intentionally not claims about real commits.
- No live CI ingestion, backend provisioning or cross-repository end-to-end run is implemented; those are NOT_EXECUTED.


## Scope and ownership

Owns cross-repository compatibility evidence.

## Planned capabilities

- Pinned component revisions and platform matrix
- Editor, agent, terminal and toolchain scenarios
- Explicit VERIFIED, FAILED and NOT_EXECUTED results

## Security and correctness requirements

Pin exact component revisions; do not equate queued or skipped CI with success. Record platform, commands, artifacts and failures.

## Qualification criteria

Exercise file, agent and terminal concurrency; test incompatible service versions and unavailable backends. Record exact revisions, commands, platform and actual outcomes. Unexecuted checks remain NOT_EXECUTED.

## First implementation milestone

Execute a smoke scenario and record exact revisions and actual test outcomes.

## Ecosystem

- [Desktop IDE](https://github.com/atto-studio/atto-studio.rs): first-class source, agent chat and terminal tabs.
- [Harness](https://github.com/atto-studio/atto-harness.rs) and [agent runtime](https://github.com/atto-studio/atto-agent.rs): reusable headless execution.
- [Protocol](https://github.com/atto-studio/atto-studio-protocol.rs): versioned internal contracts.
- [Atto language and tooling](https://github.com/atto-lang): canonical syntax, compiler, indexing and developer services.

## Engineering principles

Local-first, model-independent, explicit permissions, bounded resources, recoverable state and reproducible evidence. Keep desktop components in one Rust workspace. Target macOS, Linux and Windows where applicable; platform support must be demonstrated by tests.

## Development roadmap

1. Establish repository documentation (this pass).
2. Define interfaces, architecture, fixtures and minimal buildable scaffolding.
3. Implement and qualify the first milestone with executable positive and negative tests.

## Contributing

Use focused pull requests with tests and documented limitations. Do not claim support without execution evidence. Licensing and contribution policies will be established separately. Public visibility is not a license grant. Report suspected vulnerabilities privately to maintainers; a dedicated disclosure channel is pending. Never commit credentials or private source.
