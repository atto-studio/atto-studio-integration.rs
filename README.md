# atto-studio-integration.rs

End-to-end qualification for [Atto Studio](https://github.com/atto-studio), a native Rust IDE and model-independent AI coding harness.

## Status

**Rust prototype.** The integration test combines six pinned Rust libraries in memory. It checks missing approval, a stale proposal, a fresh edit after closing a chat view and cancellation. The broader capabilities and acceptance criteria below remain design goals.

## Local checks

With stable Rust and Cargo installed, run `cargo test --all-targets` from the repository root. The first build fetches pinned Git dependencies.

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
