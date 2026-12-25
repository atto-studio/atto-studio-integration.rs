# atto-studio-integration.rs — cross-repo scenarios

Status: design notes for the current prototype. The README remains the
authority on scope.

## Role in the workspace

This crate depends on all six others and exists to prove the composition:

```
agent ─────────────┐
models ────────────┤
protocol ──► harness ──► studio ──► (this crate's tests)
              ▲           ▲
sandbox ──────┴───────────┘
```

The inline test in `src/lib.rs` pins one scenario (review preserves
intervening edits). `tests/contract.rs` adds the surrounding scenario suite,
written the way an application would drive the stack — session, scripted
model, harness, approval, buffer.

## Scenarios pinned by the external tests

### 1. Full loop convergence

attach → propose → review-apply → model exhausts (`Stop::Empty`) →
detach (still active) → re-propose → commit → cancel (latches; further
proposals return `Stop::Cancelled`). This is the session lifecycle the host
shell will implement, exercised end to end.

### 2. Budget starvation

Budget 0 ⇒ `Stop::Budget` before inference; the buffer is untouched.

### 3. Unreviewed patches never land

`apply(patch, None)` is `Rejection::Denied` repeatedly; the buffer never
changes without an approval.

### 4. Ceiling ownership

The harness's `max_bytes` rejects *before* the buffer's limit is consulted:
oversized proposals stop at the harness (`Stop::TooLarge`), oversized local
edits stop at the buffer (`Conflict::TooLarge`). One failure, one owner.

### 5. Human/agent alternation

Local edit bumps the revision; the agent's stale review conflicts (preserving
the human's text); a re-proposed patch at the new revision commits. This is
the core "external agents must not silently overwrite dirty buffers"
requirement from the studio README.

### 6. Tab routing

`Tab::{File, Chat, Terminal}` with equal ids are distinct — the routing
contract the UI will rely on.

### 7. Patch vocabulary round-trip

A patch produced by the harness carries exactly the coordinates the buffer
and approval consume; the whole stack agrees on one value.

## Design rules for future scenarios

- Every scenario drives the **public API only** — no reaching into crate
  internals, no re-declaring types.
- Every assertion names the *why* in a comment or message; a scenario test
  that fails should explain the regression by itself.
- Budgets, limits and ids are small and explicit (`7`, `20`, `3`) so the
  expected state is computable by hand.