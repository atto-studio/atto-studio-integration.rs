//! External integration tests spanning all six crates.
//!
//! The inline test in `src/lib.rs` pins one scenario. These tests pin the
//! composition itself: the full agent loop (scripted model → harness →
//! protocol patch → sandbox approval → buffer) and the loop's termination
//! conditions, driven from outside the crate the way an application would.

use atto_agent::Session;
use atto_harness::{propose, Stop};
use atto_studio::{Buffer, Rejection, Tab};
use atto_studio_models::Scripted;
use atto_studio_protocol::{Conflict, Patch};
use atto_studio_sandbox::Approval;

/// Run one proposal through the harness and apply it if reviewed.
///
/// `Ok(())` means the buffer committed the patch. `Err((stop, None))` means
/// the harness stopped before producing a patch; `Err((_, Some(rejection)))`
/// means a patch was produced but the buffer rejected it.
fn reviewed_apply(
    session: &Session,
    model: &mut impl Iterator<Item = String>,
    buffer: &mut Buffer,
    budget: &mut usize,
) -> Result<(), (Stop, Option<Rejection>)> {
    let patch = match propose(model, 7, buffer.snapshot().1, session.active(), budget, 20) {
        Ok(patch) => patch,
        Err(stop) => return Err((stop, None)),
    };
    let grant = Approval::reviewed(patch.document, patch.revision, patch.replacement.clone());
    match buffer.apply(patch, Some(grant)) {
        Ok(()) => Ok(()),
        Err(rejection) => Err((Stop::Empty, Some(rejection))),
    }
}

#[test]
fn full_loop_converges_a_document() {
    let mut session = Session::default();
    session.attach();
    let mut buffer = Buffer::open(7, "start".into(), 20);
    let mut budget = 3;
    let mut model = Scripted(Some("step-1".into()));

    // First reviewed proposal lands.
    assert!(matches!(reviewed_apply(&session, &mut model, &mut buffer, &mut budget), Ok(())));
    assert_eq!(buffer.snapshot(), (7, 1, "step-1"));

    // The scripted model is now exhausted: the loop stops with Empty.
    assert_eq!(
        reviewed_apply(&session, &mut model, &mut buffer, &mut budget),
        Err((Stop::Empty, None))
    );

    // Detaching does not cancel; only cancel() does.
    session.detach();
    let mut model = Scripted(Some("step-2".into()));
    assert!(matches!(reviewed_apply(&session, &mut model, &mut buffer, &mut budget), Ok(())));
    assert_eq!(buffer.snapshot(), (7, 2, "step-2"));

    // Cancellation latches: no further proposals, whatever else happens.
    session.cancel();
    let mut model = Scripted(Some("never".into()));
    assert_eq!(
        reviewed_apply(&session, &mut model, &mut buffer, &mut budget),
        Err((Stop::Cancelled, None))
    );
    assert_eq!(buffer.snapshot(), (7, 2, "step-2"));
}

#[test]
fn budget_starvation_stops_the_loop() {
    let session = Session::default();
    let mut buffer = Buffer::open(7, String::new(), 20);
    let mut budget = 0;
    let mut model = Scripted(Some("unproposed".into()));
    assert_eq!(
        reviewed_apply(&session, &mut model, &mut buffer, &mut budget),
        Err((Stop::Budget, None))
    );
    assert_eq!(buffer.snapshot(), (7, 0, ""), "starved loop changes nothing");
}

#[test]
fn unreviewed_patches_never_reach_the_buffer() {
    let session = Session::default();
    let mut buffer = Buffer::open(7, "base".into(), 20);
    let mut budget = 1;
    let mut model = Scripted(Some("pending".into()));
    let patch = propose(&mut model, 7, 0, session.active(), &mut budget, 20).unwrap();

    assert_eq!(buffer.apply(patch.clone(), None), Err(Rejection::Denied));
    // A second denial with the same coordinates is still a denial.
    assert_eq!(buffer.apply(patch, None), Err(Rejection::Denied));
    assert_eq!(buffer.snapshot(), (7, 0, "base"));
}

#[test]
fn oversized_proposal_is_stopped_by_the_harness_not_the_buffer() {
    let session = Session::default();
    let mut buffer = Buffer::open(7, String::new(), 20);
    let mut budget = 1;
    let mut model = Scripted(Some("x".repeat(21)));
    // The harness ceiling (20) rejects before the buffer's limit (20) matters.
    assert_eq!(
        reviewed_apply(&session, &mut model, &mut buffer, &mut budget),
        Err((Stop::TooLarge, None))
    );
    assert_eq!(buffer.snapshot(), (7, 0, ""));
}

#[test]
fn human_and_agent_edits_alternate_cleanly() {
    let mut session = Session::default();
    let mut buffer = Buffer::open(7, "v0".into(), 20);
    let mut budget = 2;

    // Human edits locally.
    buffer.edit("v1-human".into()).unwrap();
    assert_eq!(buffer.snapshot(), (7, 1, "v1-human"));

    // Agent proposes against the stale revision 0: reviewed, but stale.
    let mut model = Scripted(Some("v1-agent".into()));
    let patch = propose(&mut model, 7, 0, session.active(), &mut budget, 20).unwrap();
    let grant = Approval::reviewed(7, 0, "v1-agent".into());
    assert_eq!(
        buffer.apply(patch, Some(grant)),
        Err(Rejection::Conflict(Conflict::Stale))
    );
    assert_eq!(buffer.snapshot(), (7, 1, "v1-human"));

    // Agent re-proposes against revision 1 and it commits.
    let mut model = Scripted(Some("v2-agent".into()));
    let patch = propose(&mut model, 7, 1, session.active(), &mut budget, 20).unwrap();
    let grant = Approval::reviewed(7, 1, "v2-agent".into());
    buffer.apply(patch, Some(grant)).unwrap();
    assert_eq!(buffer.snapshot(), (7, 2, "v2-agent"));
}

#[test]
fn tabs_route_documents_without_conflating_them() {
    // Tab identity is part of the routing contract: same id, different tab.
    let tabs = [Tab::File(7), Tab::Chat(7), Tab::Terminal(7)];
    assert_eq!(tabs[0], Tab::File(7));
    assert_ne!(tabs[0], tabs[1]);
    assert_ne!(tabs[1], tabs[2]);
}

#[test]
fn patch_vocabulary_round_trips_through_the_stack() {
    // A patch produced by the harness carries exactly the coordinates the
    // buffer and approval use; prove it end to end with one value.
    let mut model = Scripted(Some("payload".into()));
    let mut budget = 1;
    let patch: Patch = propose(&mut model, 9, 4, true, &mut budget, 4096).unwrap();
    assert_eq!(patch.document, 9);
    assert_eq!(patch.revision, 4);
    assert_eq!(patch.replacement, "payload");
    let mut buffer = Buffer::open(9, String::new(), 4096);
    buffer.edit("base".into()).unwrap(); // revision now 1; patch targets 4 → stale
    let grant = Approval::reviewed(9, 4, "payload".into());
    assert_eq!(
        buffer.apply(patch, Some(grant)),
        Err(Rejection::Conflict(Conflict::Stale))
    );
}