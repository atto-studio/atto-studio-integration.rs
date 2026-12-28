//! Contract tests for the public surface of `atto-studio-integration`.
//!
//! These pin the crate's own contract — revision pinning, honest verdict
//! classification, protocol compatibility, the platform matrix and the
//! bundled evidence fixture — from outside the crate, the way an
//! application would use it. The earlier version of this file imported
//! sibling crates (`atto_agent`, `atto_harness`, `atto_studio`, …) that
//! this crate does not depend on, so it could never compile here; the
//! cross-crate composition is exercised by each sibling crate's own
//! tests, not by this evidence-bookkeeping crate.

use atto_studio_integration::{
    build_report, classify, default_scenarios, load_fixture_bundle, protocol_compatible,
    validate_revision, ComponentPin, EvidenceBundle, IntegrationError, Platform, RawOutcome,
    RawState, Verdict, EVIDENCE_SCHEMA_VERSION, MAX_ARGV, MAX_ARTIFACTS, MAX_DETAIL_BYTES,
    MAX_PINS, MAX_RESULTS,
};

fn sha(ch: char) -> String {
    std::iter::repeat(ch).take(40).collect()
}

fn raw(scenario: &str, component: &str, revision: &str, state: RawState) -> RawOutcome {
    RawOutcome {
        scenario_id: scenario.to_owned(),
        component: component.to_owned(),
        revision: revision.to_owned(),
        state,
        exit_code: None,
        command: vec!["atto-integration".to_owned(), "smoke".to_owned()],
        artifacts: Vec::new(),
        detail: "detail".to_owned(),
    }
}

#[test]
fn limits_and_schema_version_are_pinned() {
    assert_eq!(EVIDENCE_SCHEMA_VERSION, 1);
    assert_eq!(MAX_PINS, 64);
    assert_eq!(MAX_RESULTS, 256);
    assert_eq!(MAX_ARGV, 32);
    assert_eq!(MAX_DETAIL_BYTES, 512);
    assert_eq!(MAX_ARTIFACTS, 32);
}

#[test]
fn platform_matrix_has_six_entries_and_host_is_in_it() {
    let matrix = Platform::matrix();
    assert_eq!(matrix.len(), 6);
    assert!(matrix.contains(&Platform::host()));
    assert_eq!(matrix[0], Platform::MacosArm64);
    assert_eq!(matrix[5], Platform::WindowsArm64);
}

#[test]
fn verdict_labels_are_stable() {
    assert_eq!(Verdict::Verified.label(), "VERIFIED");
    assert_eq!(Verdict::Failed.label(), "FAILED");
    assert_eq!(Verdict::NotExecuted.label(), "NOT_EXECUTED");
    assert_eq!(Verdict::Verified.to_string(), "VERIFIED");
}

#[test]
fn revisions_must_be_full_lowercase_git_shas() {
    validate_revision(&sha('a')).expect("valid");
    validate_revision("0123456789abcdef0123456789abcdef01234567").expect("valid");
    for bad in [
        "",
        "main",
        "v1.0.0",
        &sha('a')[..39],
        &"A".repeat(40),
        &"g".repeat(40),
    ] {
        assert_eq!(
            validate_revision(bad).expect_err("bad revision"),
            IntegrationError::InvalidRevision,
            "{bad}"
        );
    }
}

#[test]
fn classification_is_fail_closed() {
    let rev = sha('a');
    let mut ok = raw("s", "comp", &rev, RawState::Completed);
    ok.exit_code = Some(0);
    assert_eq!(classify(&ok).expect("ok"), Verdict::Verified);
    ok.exit_code = Some(2);
    assert_eq!(classify(&ok).expect("failed"), Verdict::Failed);
    ok.exit_code = None;
    assert!(
        classify(&ok).is_err(),
        "completed without exit code must fail"
    );
    for state in [
        RawState::Queued,
        RawState::Skipped,
        RawState::Cancelled,
        RawState::FailedToStart,
    ] {
        let mut item = raw("s", "comp", &rev, state);
        item.exit_code = Some(0);
        assert_eq!(classify(&item).expect("not executed"), Verdict::NotExecuted);
    }
}

#[test]
fn protocol_compatibility_requires_same_major_and_no_newer_minor() {
    assert!(protocol_compatible("1.2", "1.2").expect("same"));
    assert!(protocol_compatible("1.2", "1.0").expect("older minor"));
    assert!(!protocol_compatible("1.2", "1.3").expect("newer minor"));
    assert!(!protocol_compatible("1.2", "2.0").expect("newer major"));
    assert!(!protocol_compatible("1.2", "0.9").expect("older major"));
    assert!(protocol_compatible("1.2", "bad").is_err());
    assert!(protocol_compatible("1.2.3", "1.2").is_err());
}

#[test]
fn fixture_bundle_builds_a_report() {
    let bundle: EvidenceBundle = load_fixture_bundle().expect("fixture bundle");
    assert_eq!(bundle.schema_version, EVIDENCE_SCHEMA_VERSION);
    let report = build_report(&bundle).expect("report from fixture");
    assert_eq!(report.schema_version, EVIDENCE_SCHEMA_VERSION);
    assert_eq!(report.results.len(), bundle.outcomes.len());
    assert_eq!(
        report.summary(),
        (
            report.count(Verdict::Verified),
            report.count(Verdict::Failed),
            report.count(Verdict::NotExecuted)
        )
    );
    assert!(report
        .to_markdown()
        .starts_with("# Atto Studio integration qualification report"));
}

#[test]
fn default_scenarios_are_valid_and_nonempty() {
    let scenarios = default_scenarios();
    assert!(!scenarios.is_empty());
    for scenario in &scenarios {
        scenario.validate().expect("default scenario validates");
        assert!(!scenario.command.is_empty());
    }
}

#[test]
fn component_pins_reject_wrong_repository() {
    let pin = ComponentPin::new("x", &sha('a'), "https://github.com/atto-studio/x").expect("pin");
    pin.validate().expect("valid pin");
    assert_eq!(
        ComponentPin::new("x", &sha('a'), "https://evil.example/x")
            .expect_err("host")
            .code(),
        "INTEGRATION_INVALID_PIN"
    );
}
