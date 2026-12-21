//! Integration tests for revision pinning, honest verdict classification,
//! smoke scenarios, markdown reports and fixture loading.

use atto_studio_integration::{
    build_report, classify, default_scenarios, load_fixture_bundle, protocol_compatible,
    run_qualification, run_with_executor, validate_revision, ComponentPin, EvidenceBundle,
    IntegrationError, Platform, QualificationReport, RawOutcome, RawState, Scenario, ScenarioKind,
    Verdict,
};

fn sha(ch: char) -> String {
    std::iter::repeat(ch).take(40).collect()
}

fn pin(component: &str, revision: &str) -> ComponentPin {
    ComponentPin::new(
        component,
        revision,
        &format!("https://github.com/atto-studio/{component}"),
    )
    .expect("pin")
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

fn scenario(id: &str, component: &str, kind: ScenarioKind) -> Scenario {
    Scenario {
        id: id.to_owned(),
        component: component.to_owned(),
        kind,
        description: "scenario".to_owned(),
        command: vec!["atto-integration".to_owned(), "smoke".to_owned()],
    }
}

#[test]
fn revisions_must_be_full_lowercase_git_shas() {
    validate_revision(&sha('a')).expect("valid");
    validate_revision("0123456789abcdef0123456789abcdef01234567").expect("valid");
    for bad in [
        "",
        "main",
        "v1.0.0",
        "HEAD",
        &sha('a')[..39],
        &format!("{}0", sha('a')),
        &"A".repeat(40),
        &"g".repeat(40),
        &format!(" {}", sha('a')),
    ] {
        assert_eq!(
            validate_revision(bad).expect_err("bad revision"),
            IntegrationError::InvalidRevision,
            "{bad}"
        );
    }
}

#[test]
fn component_pins_validate_repository_names_and_revisions() {
    let good = pin("atto-studio.rs", &sha('a'));
    good.validate().expect("valid pin");
    let atto_lang = ComponentPin::new(
        "atto-lang",
        &sha('b'),
        "https://github.com/atto-lang/atto-lang",
    )
    .expect("atto-lang pin");
    assert_eq!(atto_lang.component, "atto-lang");

    // Wrong host/repository is rejected.
    assert_eq!(
        ComponentPin::new("x", &sha('a'), "https://evil.example/x")
            .expect_err("host")
            .code(),
        "INTEGRATION_INVALID_PIN"
    );
    assert_eq!(
        ComponentPin::new("x", &sha('a'), "https://github.com/other/x")
            .expect_err("org")
            .code(),
        "INTEGRATION_INVALID_PIN"
    );
    // Short SHA is rejected.
    assert_eq!(
        ComponentPin::new("x", "abc123", "https://github.com/atto-studio/x").expect_err("short"),
        IntegrationError::InvalidRevision
    );
    // Bad component names.
    for bad in ["", "-x", "x-", "Upper", "a b", "a".repeat(65).as_str()] {
        assert_eq!(
            ComponentPin::new(bad, &sha('a'), "https://github.com/atto-studio/x")
                .expect_err("name")
                .code(),
            "INTEGRATION_INVALID_PIN",
            "{bad}"
        );
    }
}

#[test]
fn verdict_classification_is_fail_closed_and_never_trusts_skips() {
    let rev = sha('a');
    // Completed with exit 0 is VERIFIED only when a command is present.
    let mut ok = raw("s", "comp", &rev, RawState::Completed);
    ok.exit_code = Some(0);
    assert_eq!(classify(&ok).expect("ok"), Verdict::Verified);
    // Completed without command fails closed.
    ok.command.clear();
    assert_eq!(
        classify(&ok).expect_err("no command"),
        IntegrationError::InvalidInput { field: "command" }
    );
    ok.command.push("cmd".to_owned());
    // Completed with nonzero exit is FAILED.
    ok.exit_code = Some(2);
    assert_eq!(classify(&ok).expect("failed"), Verdict::Failed);
    // Completed without exit code is inconsistent.
    ok.exit_code = None;
    assert_eq!(
        classify(&ok).expect_err("no exit"),
        IntegrationError::InconsistentOutcome {
            reason: "completed outcome is missing an exit code"
        }
    );
    // Queued/skipped/cancelled/failed-to-start are NOT_EXECUTED even when a
    // stray exit code is attached at classification level.
    for state in [
        RawState::Queued,
        RawState::Skipped,
        RawState::Cancelled,
        RawState::FailedToStart,
    ] {
        let mut item = raw("s", "comp", &rev, state);
        item.exit_code = Some(0);
        assert_eq!(
            classify(&item).expect("not executed"),
            Verdict::NotExecuted,
            "{state:?}"
        );
    }
    // But report building rejects a non-completed raw outcome carrying an exit
    // code so that fabricated success is caught.
    let bundle = EvidenceBundle {
        schema_version: 1,
        platform: Platform::MacosArm64,
        integrator_revision: sha('f'),
        generated_at_ms: 1,
        pins: vec![pin("comp", &rev)],
        outcomes: vec![{
            let mut item = raw("s", "comp", &rev, RawState::Skipped);
            item.exit_code = Some(0);
            item
        }],
    };
    assert_eq!(
        build_report(&bundle).expect_err("inconsistent"),
        IntegrationError::InconsistentOutcome {
            reason: "queued or skipped result must not carry an exit code"
        }
    );
}

#[test]
fn report_requires_matching_pins_and_unique_scenarios() {
    let rev_a = sha('a');
    let rev_b = sha('b');
    let base = || EvidenceBundle {
        schema_version: 1,
        platform: Platform::LinuxX86_64,
        integrator_revision: sha('f'),
        generated_at_ms: 42,
        pins: vec![pin("a", &rev_a), pin("b", &rev_b)],
        outcomes: vec![raw("scenario-one", "a", &rev_a, RawState::Queued)],
    };

    // Baseline validates, sorts and counts honestly.
    let report = build_report(&base()).expect("report");
    assert_eq!(report.summary(), (0, 0, 1));
    assert_eq!(report.count(Verdict::Verified), 0);
    assert_eq!(report.results[0].verdict, Verdict::NotExecuted);
    assert_eq!(report.platform, Platform::LinuxX86_64);
    assert_eq!(report.generated_at_ms, 42);

    // Wrong schema / revision.
    let mut bad = base();
    bad.schema_version = 2;
    assert!(build_report(&bad).is_err());
    let mut bad = base();
    bad.integrator_revision = "main".to_owned();
    assert_eq!(
        build_report(&bad).expect_err("integrator rev"),
        IntegrationError::InvalidRevision
    );

    // Duplicate pins rejected.
    let mut bad = base();
    bad.pins.push(pin("a", &rev_a));
    assert_eq!(
        build_report(&bad).expect_err("dup pin").code(),
        "INTEGRATION_INVALID_PIN"
    );

    // Unpinned component rejected.
    let mut bad = base();
    bad.outcomes[0].component = "unknown".to_owned();
    assert_eq!(
        build_report(&bad).expect_err("unpinned").code(),
        "INTEGRATION_INVALID_PIN"
    );

    // Revision mismatch with pin rejected.
    let mut bad = base();
    bad.outcomes[0].revision = rev_b.clone();
    assert_eq!(
        build_report(&bad).expect_err("mismatch"),
        IntegrationError::RevisionMismatch
    );

    // Duplicate scenario ids rejected.
    let mut bad = base();
    bad.outcomes
        .push(raw("scenario-one", "a", &rev_a, RawState::Queued));
    assert_eq!(
        build_report(&bad).expect_err("dup scenario").code(),
        "INTEGRATION_INVALID_SCENARIO"
    );

    // Invalid scenario ids rejected.
    for bad_id in ["", "Upper", "has space", "a/b"] {
        let mut bad = base();
        bad.outcomes[0].scenario_id = bad_id.to_owned();
        assert_eq!(
            build_report(&bad).expect_err("bad id").code(),
            "INTEGRATION_INVALID_SCENARIO",
            "{bad_id}"
        );
    }

    // Completed without exit code is rejected.
    let mut bad = base();
    bad.outcomes[0].state = RawState::Completed;
    assert_eq!(
        build_report(&bad).expect_err("completed no exit"),
        IntegrationError::InconsistentOutcome {
            reason: "completed outcome is missing an exit code"
        }
    );

    // Unsafe artifact paths rejected.
    let mut bad = base();
    bad.outcomes[0].artifacts = vec!["../escape".to_owned()];
    assert_eq!(
        build_report(&bad).expect_err("artifact path"),
        IntegrationError::InvalidInput { field: "artifact" }
    );

    // Empty pins fail with a limit error.
    let mut bad = base();
    bad.pins.clear();
    bad.outcomes.clear();
    assert_eq!(
        build_report(&bad).expect_err("no pins"),
        IntegrationError::LimitExceeded { limit: 64 }
    );
}

#[test]
fn smoke_runner_classifies_real_in_process_scenarios_and_unavailable_backend() {
    let mut pins = vec![
        pin("atto-studio.rs", &sha('a')),
        pin("atto-agent.rs", &sha('b')),
        pin("atto-harness.rs", &sha('c')),
        pin("atto-studio-protocol.rs", &sha('d')),
    ];
    pins.push(
        ComponentPin::new(
            "atto-lang",
            &sha('e'),
            "https://github.com/atto-lang/atto-lang",
        )
        .expect("pin"),
    );
    // Deterministic pins produced by the fixture helper may point at a fixed
    // test revision; align pins to scenarios by using declared ones.
    let _ = &mut pins;
    let report = run_qualification(
        &default_scenarios(),
        &pins,
        Platform::MacosArm64,
        &sha('f'),
        123,
    )
    .expect("qualification");
    // Four scenarios verify; unavailable backend is NOT_EXECUTED.
    assert_eq!(report.summary(), (4, 0, 1));
    let backend = report
        .results
        .iter()
        .find(|result| result.scenario_id == "backend-unavailable")
        .expect("backend result");
    assert_eq!(backend.verdict, Verdict::NotExecuted);
    assert_eq!(backend.exit_code, None);
    assert!(backend.detail.contains("unavailable"));
    // All scenarios reference only pinned components with exact revisions.
    for result in &report.results {
        let pin = pins
            .iter()
            .find(|pin| pin.component == result.component)
            .expect("pin");
        assert_eq!(result.revision, pin.revision);
    }

    // Markdown report contains explicit verdicts, counts, pins and the honesty
    // disclaimer.
    let markdown = report.to_markdown();
    assert!(markdown.contains("**VERIFIED**"));
    assert!(markdown.contains("**NOT_EXECUTED**"));
    assert!(markdown.contains("VERIFIED 4, FAILED 0, NOT_EXECUTED 1"));
    assert!(markdown.contains("`macos-arm64`"));
    assert!(markdown.contains("never counted as VERIFIED"));
    assert!(markdown.contains(&sha('f')));
    assert!(markdown.contains("backend-unavailable"));

    // A failing negative control is reported FAILED, not verified.
    let scenarios = vec![scenario(
        "negative",
        "atto-studio.rs",
        ScenarioKind::FailingNegativeControl,
    )];
    let report =
        run_qualification(&scenarios, &pins, Platform::MacosArm64, &sha('f'), 1).expect("negative");
    assert_eq!(report.summary(), (0, 1, 0));
    assert!(report.to_markdown().contains("FAILED 1"));

    // A runner that lies about a skipped result is rejected by report
    // validation.
    let error = run_with_executor(
        &scenarios,
        &pins,
        Platform::MacosArm64,
        &sha('f'),
        1,
        |scenario, pin, _| RawOutcome {
            scenario_id: scenario.id.clone(),
            component: pin.component.clone(),
            revision: pin.revision.clone(),
            state: RawState::Skipped,
            exit_code: Some(0),
            command: scenario.command.clone(),
            artifacts: Vec::new(),
            detail: "lying skip".to_owned(),
        },
    )
    .expect_err("lying skip");
    assert_eq!(error.code(), "INTEGRATION_INCONSISTENT_OUTCOME");
}

#[test]
fn platform_and_protocol_versions_are_validated() {
    assert_eq!(Platform::matrix().len(), 6);
    assert_eq!(
        Platform::parse("macos-arm64").expect("parse"),
        Platform::MacosArm64
    );
    assert_eq!(
        Platform::parse("linux-x86_64").expect("parse").to_string(),
        "linux-x86_64"
    );
    assert_eq!(Platform::host().to_string(), Platform::host().as_str());
    assert_eq!(
        Platform::parse("macos-riscv").expect_err("bad platform"),
        IntegrationError::InvalidPlatform
    );
    assert_eq!(
        Platform::parse("Macos-Arm64").expect_err("case"),
        IntegrationError::InvalidPlatform
    );

    assert!(protocol_compatible("1.0", "1.0").expect("same"));
    assert!(protocol_compatible("1.3", "1.2").expect("older minor"));
    assert!(!protocol_compatible("1.0", "1.1").expect("newer minor"));
    assert!(!protocol_compatible("1.0", "2.0").expect("major"));
    assert!(!protocol_compatible("2.0", "1.9").expect("major"));
    for bad in ["", "1", "1.2.3", "a.b", "1.x", "1.2.3.4", ".1"] {
        assert_eq!(
            protocol_compatible(bad, "1.0").expect_err("bad version"),
            IntegrationError::InvalidInput {
                field: "protocol_version"
            },
            "{bad}"
        );
    }
}

#[test]
fn fixture_bundle_loads_and_renders_expected_report() {
    let bundle = load_fixture_bundle().expect("fixture");
    let report = build_report(&bundle).expect("report");
    assert_eq!(report.platform, Platform::MacosArm64);
    assert_eq!(report.pins.len(), 5);
    // Fixture has 4 verified, 0 failed, 3 not executed (unavailable + queued +
    // skipped).
    assert_eq!(report.summary(), (4, 0, 3));
    let markdown = report.to_markdown();
    assert!(markdown.contains("| file-concurrency |"));
    assert!(markdown.contains("**NOT_EXECUTED**"));
    assert!(markdown.contains("logs/file-concurrency.txt"));
    assert!(markdown.contains("atto-lang"));
    // Demo pins are clearly labelled as placeholder evidence outside the report
    // and do not point at real repository commits.
    assert_eq!(bundle.pins[0].revision, sha('a'));

    // Round-trip JSON serialization of a report-relevant bundle.
    let json = serde_json::to_string(&bundle).expect("serialize");
    let decoded: EvidenceBundle = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, bundle);
    // Unknown fields in evidence JSON are rejected.
    let with_extra = json.replacen("{", "{\"extra\":1,", 1);
    assert!(serde_json::from_str::<EvidenceBundle>(&with_extra).is_err());

    // Negative report is honest when only queued outcomes exist.
    let queued_only = EvidenceBundle {
        schema_version: 1,
        platform: Platform::WindowsArm64,
        integrator_revision: sha('f'),
        generated_at_ms: 0,
        pins: bundle.pins.clone(),
        outcomes: vec![],
    };
    let empty: QualificationReport = build_report(&queued_only).expect("empty report");
    assert_eq!(empty.summary(), (0, 0, 0));
    assert!(empty
        .to_markdown()
        .contains("VERIFIED 0, FAILED 0, NOT_EXECUTED 0"));
}
