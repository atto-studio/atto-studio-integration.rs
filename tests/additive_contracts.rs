//! Additive contract tests: boundaries and negative cases not covered by
//! `tests/integration.rs`. Public API only.

use atto_studio_integration::{
    build_report, classify, default_scenarios, load_fixture_bundle, protocol_compatible,
    run_builtin, run_with_executor, validate_revision, ComponentPin, EvidenceBundle,
    IntegrationError, Platform, RawOutcome, RawState, Scenario, ScenarioKind, Verdict,
    EVIDENCE_SCHEMA_VERSION, MAX_ARGV, MAX_ARG_BYTES, MAX_ARTIFACTS, MAX_DETAIL_BYTES, MAX_PINS,
    MAX_RESULTS,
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

fn bundle_with(outcomes: Vec<RawOutcome>) -> EvidenceBundle {
    EvidenceBundle {
        schema_version: EVIDENCE_SCHEMA_VERSION,
        platform: Platform::LinuxX86_64,
        integrator_revision: sha('f'),
        generated_at_ms: 7,
        pins: vec![pin("comp", &sha('a'))],
        outcomes,
    }
}

#[test]
fn platform_matrix_round_trips_and_rejects_near_misses() {
    assert_eq!(Platform::matrix().len(), 6);
    let mut seen = std::collections::BTreeSet::new();
    for platform in Platform::matrix() {
        assert!(seen.insert(platform.as_str()));
        assert_eq!(Platform::parse(platform.as_str()).expect("parse"), platform);
        assert_eq!(platform.to_string(), platform.as_str());
    }
    assert!(Platform::matrix().contains(&Platform::host()));
    for bad in [
        "",
        "windows",
        "linux",
        "macos-arm64 ",
        " macos-arm64",
        "linux-arm64\n",
        "win-x86_64",
    ] {
        assert_eq!(
            Platform::parse(bad).expect_err("bad platform"),
            IntegrationError::InvalidPlatform,
            "{bad:?}"
        );
    }
    assert_eq!(EVIDENCE_SCHEMA_VERSION, 1);
    assert_eq!(MAX_PINS, 64);
    assert_eq!(MAX_RESULTS, 256);
    assert_eq!(MAX_ARGV, 32);
    assert_eq!(MAX_ARG_BYTES, 512);
    assert_eq!(MAX_ARTIFACTS, 32);
    assert_eq!(MAX_DETAIL_BYTES, 512);
}

#[test]
fn revision_and_pin_boundaries() {
    validate_revision(&"0".repeat(40)).expect("all zeros");
    validate_revision(&"f".repeat(40)).expect("all f");
    for bad in [
        "a".repeat(41),
        format!("{} ", sha('a')),
        format!("\t{}", sha('a')),
    ] {
        assert_eq!(
            validate_revision(&bad).expect_err("bad revision"),
            IntegrationError::InvalidRevision,
            "{bad:?}"
        );
    }
    // Component name: 64 chars ok, 65 rejected; path-like names are allowed.
    pin(&"a".repeat(64), &sha('a'))
        .validate()
        .expect("64-char component");
    assert_eq!(
        ComponentPin::new(
            &"a".repeat(65),
            &sha('a'),
            "https://github.com/atto-studio/x"
        )
        .expect_err("65-char component")
        .code(),
        "INTEGRATION_INVALID_PIN"
    );
    pin("a/b.c_d-1", &sha('a'))
        .validate()
        .expect("path-like component");
    // Repository: http (not https), empty suffix host, and control chars fail.
    for repo in [
        "http://github.com/atto-studio/x",
        "https://github.com/atto-studio",
        "https://github.com/atto-studio/x\ty",
    ] {
        assert_eq!(
            ComponentPin::new("x", &sha('a'), repo)
                .expect_err("bad repo")
                .code(),
            "INTEGRATION_INVALID_PIN",
            "{repo:?}"
        );
    }
    // A struct-literal pin mutated after construction is still validated.
    let mut mutated = pin("x", &sha('a'));
    mutated.repository = "https://evil.example/x".to_owned();
    assert_eq!(
        mutated.validate().expect_err("mutated repo").code(),
        "INTEGRATION_INVALID_PIN"
    );
}

#[test]
fn scenario_validation_boundaries() {
    let ok = scenario(&"a".repeat(64), "comp", ScenarioKind::FileConcurrency);
    ok.validate().expect("64-char scenario id");
    let bad = scenario(&"a".repeat(65), "comp", ScenarioKind::FileConcurrency);
    assert_eq!(
        bad.validate().expect_err("65-char id").code(),
        "INTEGRATION_INVALID_SCENARIO"
    );
    let mut bad = scenario("s", "comp", ScenarioKind::FileConcurrency);
    bad.description = "d".repeat(MAX_DETAIL_BYTES);
    bad.validate().expect("512-char description");
    bad.description = "d".repeat(MAX_DETAIL_BYTES + 1);
    assert_eq!(
        bad.validate().expect_err("513-char description").code(),
        "INTEGRATION_INVALID_INPUT"
    );
    let mut bad = scenario("s", "comp", ScenarioKind::FileConcurrency);
    bad.description = "bad\ndescription".to_owned();
    assert_eq!(
        bad.validate().expect_err("control description").code(),
        "INTEGRATION_INVALID_INPUT"
    );
    let mut bad = scenario("s", "comp", ScenarioKind::FileConcurrency);
    bad.command = vec!["x".to_owned(); MAX_ARGV];
    bad.validate().expect("32 argv entries");
    bad.command.push("x".to_owned());
    assert_eq!(
        bad.validate().expect_err("33 argv entries").code(),
        "INTEGRATION_INVALID_INPUT"
    );
    let mut bad = scenario("s", "comp", ScenarioKind::FileConcurrency);
    bad.command = vec!["x".repeat(MAX_ARG_BYTES)];
    bad.validate().expect("512-byte argv entry");
    bad.command = vec!["x".repeat(MAX_ARG_BYTES + 1)];
    assert_eq!(
        bad.validate().expect_err("513-byte argv entry").code(),
        "INTEGRATION_INVALID_INPUT"
    );
    let mut bad = scenario("s", "comp", ScenarioKind::FileConcurrency);
    bad.command = vec!["bad\0arg".to_owned()];
    assert_eq!(
        bad.validate().expect_err("nul argv").code(),
        "INTEGRATION_INVALID_INPUT"
    );
}

#[test]
fn classify_boundaries_and_artifact_paths() {
    let rev = sha('a');
    // Non-completed states may carry an empty command at classify level.
    let mut queued = raw("s", "comp", &rev, RawState::Queued);
    queued.command.clear();
    assert_eq!(
        classify(&queued).expect("queued empty command"),
        Verdict::NotExecuted
    );
    // Negative exit codes are FAILED, not VERIFIED.
    let mut failed = raw("s", "comp", &rev, RawState::Completed);
    failed.exit_code = Some(-1);
    assert_eq!(classify(&failed).expect("negative exit"), Verdict::Failed);
    // Detail: 512 ok, 513 rejected; control characters rejected.
    let mut ok = raw("s", "comp", &rev, RawState::Queued);
    ok.detail = "d".repeat(MAX_DETAIL_BYTES);
    classify(&ok).expect("512-char detail");
    ok.detail = "d".repeat(MAX_DETAIL_BYTES + 1);
    assert_eq!(
        classify(&ok).expect_err("513-char detail").code(),
        "INTEGRATION_INVALID_INPUT"
    );
    // Artifact count and path shape.
    let mut ok = raw("s", "comp", &rev, RawState::Queued);
    ok.artifacts = (0..MAX_ARTIFACTS)
        .map(|i| format!("logs/{i}.txt"))
        .collect();
    classify(&ok).expect("32 artifacts");
    ok.artifacts.push("logs/extra.txt".to_owned());
    assert_eq!(
        classify(&ok).expect_err("33 artifacts"),
        IntegrationError::LimitExceeded {
            limit: MAX_ARTIFACTS
        }
    );
    for bad_path in [
        "/abs.txt",
        "a//b.txt",
        "a/./b.txt",
        "a/../b.txt",
        "a:b.txt",
        "a\\b.txt",
        "a b.txt",
        "",
    ] {
        let mut item = raw("s", "comp", &rev, RawState::Queued);
        item.artifacts = vec![bad_path.to_owned()];
        assert_eq!(
            classify(&item).expect_err("bad artifact").code(),
            "INTEGRATION_INVALID_INPUT",
            "{bad_path:?}"
        );
    }
    let mut item = raw("s", "comp", &rev, RawState::Queued);
    item.artifacts = vec!["logs/ok-1_2.txt".to_owned()];
    classify(&item).expect("nested artifact path");
}

#[test]
fn protocol_versions_compare_numerically_and_reject_overflow() {
    assert!(protocol_compatible("0.0", "0.0").expect("zero versions"));
    assert!(protocol_compatible("1.10", "1.9").expect("numeric minor"));
    assert!(!protocol_compatible("1.9", "1.10").expect("numeric minor reverse"));
    assert!(protocol_compatible("4294967295.0", "4294967295.0").expect("u32 max"));
    for bad in ["1.", ".0", "1.0 ", " 1.0", "4294967296.0", "-1.0", "1.-1"] {
        assert_eq!(
            protocol_compatible(bad, "1.0")
                .expect_err("bad host version")
                .code(),
            "INTEGRATION_INVALID_INPUT",
            "{bad:?}"
        );
        assert_eq!(
            protocol_compatible("1.0", bad)
                .expect_err("bad component version")
                .code(),
            "INTEGRATION_INVALID_INPUT",
            "{bad:?}"
        );
    }
}

#[test]
fn build_report_sorts_and_escapes_and_enforces_limits() {
    // Unsorted pins and outcomes come back sorted.
    let bundle = EvidenceBundle {
        schema_version: 1,
        platform: Platform::WindowsX86_64,
        integrator_revision: sha('f'),
        generated_at_ms: 9,
        pins: vec![pin("zeta", &sha('a')), pin("alpha", &sha('b'))],
        outcomes: vec![
            raw("z-last", "zeta", &sha('a'), RawState::Queued),
            raw("a-first", "alpha", &sha('b'), RawState::Queued),
        ],
    };
    let report = build_report(&bundle).expect("sorted report");
    assert_eq!(report.pins[0].component, "alpha");
    assert_eq!(report.results[0].scenario_id, "a-first");
    assert_eq!(report.summary(), (0, 0, 2));

    // Markdown escapes pipes and backticks in detail text.
    let mut item = raw("s", "comp", &sha('a'), RawState::Queued);
    item.detail = "a | b `c`".to_owned();
    let report = build_report(&bundle_with(vec![item])).expect("escaped report");
    assert!(report.to_markdown().contains(r"a \| b \`c\`"));

    // Pin / outcome limits are enforced before per-item validation.
    let mut bad = bundle_with(Vec::new());
    bad.pins = (0..MAX_PINS + 1)
        .map(|i| pin(&format!("c{i}"), &sha('a')))
        .collect();
    assert_eq!(
        build_report(&bad).expect_err("too many pins"),
        IntegrationError::LimitExceeded { limit: MAX_PINS }
    );
    let mut bad = bundle_with(Vec::new());
    bad.outcomes = (0..MAX_RESULTS + 1)
        .map(|i| raw(&format!("s{i}"), "comp", &sha('a'), RawState::Queued))
        .collect();
    assert_eq!(
        build_report(&bad).expect_err("too many outcomes"),
        IntegrationError::LimitExceeded { limit: MAX_RESULTS }
    );
}

#[test]
fn run_with_executor_fails_closed_and_skips_invalid_scenarios() {
    let pins = vec![pin("comp", &sha('a'))];
    // Empty scenario list yields an empty (but valid) report.
    let report = run_with_executor(&[], &pins, Platform::LinuxArm64, &sha('f'), 1, |_, _, _| {
        panic!("executor must not run for an empty scenario list")
    })
    .expect("empty run");
    assert_eq!(report.summary(), (0, 0, 0));

    // An invalid scenario is rejected before the executor is invoked.
    let mut called = false;
    let bad = scenario("Bad Id", "comp", ScenarioKind::FileConcurrency);
    assert_eq!(
        run_with_executor(
            &[bad],
            &pins,
            Platform::LinuxArm64,
            &sha('f'),
            1,
            |_, _, _| {
                called = true;
                raw("x", "comp", &sha('a'), RawState::Queued)
            }
        )
        .expect_err("invalid scenario")
        .code(),
        "INTEGRATION_INVALID_SCENARIO"
    );
    assert!(!called);

    // Executor returning a mismatched revision fails closed.
    let good = scenario("s", "comp", ScenarioKind::FileConcurrency);
    assert_eq!(
        run_with_executor(
            std::slice::from_ref(&good),
            &pins,
            Platform::LinuxArm64,
            &sha('f'),
            1,
            |_, _, _| { raw("s", "comp", &sha('b'), RawState::Queued) }
        )
        .expect_err("revision mismatch"),
        IntegrationError::RevisionMismatch
    );
    // Executor returning a completed outcome without an exit code fails closed.
    assert_eq!(
        run_with_executor(
            &[good],
            &pins,
            Platform::LinuxArm64,
            &sha('f'),
            1,
            |_, _, _| { raw("s", "comp", &sha('a'), RawState::Completed) }
        )
        .expect_err("completed without exit")
        .code(),
        "INTEGRATION_INCONSISTENT_OUTCOME"
    );
}

#[test]
fn run_builtin_covers_every_scenario_kind() {
    let p = pin("comp", &sha('a'));
    let cases = [
        (ScenarioKind::FileConcurrency, RawState::Completed, Some(0)),
        (ScenarioKind::AgentScenario, RawState::Completed, Some(0)),
        (
            ScenarioKind::TerminalConcurrency,
            RawState::Completed,
            Some(0),
        ),
        (
            ScenarioKind::IncompatibleService,
            RawState::Completed,
            Some(0),
        ),
        (
            ScenarioKind::UnavailableBackend,
            RawState::FailedToStart,
            None,
        ),
        (
            ScenarioKind::FailingNegativeControl,
            RawState::Completed,
            Some(1),
        ),
    ];
    for (kind, state, exit_code) in cases {
        let outcome = run_builtin(&scenario("s", "comp", kind), &p, Platform::LinuxX86_64);
        assert_eq!(outcome.state, state, "{kind:?}");
        assert_eq!(outcome.exit_code, exit_code, "{kind:?}");
        assert_eq!(outcome.revision, sha('a'));
    }
    // The default scenario set is complete and validates.
    let defaults = default_scenarios();
    assert_eq!(defaults.len(), 5);
    for item in &defaults {
        item.validate().expect("default scenario validates");
    }
}

#[test]
fn additive_atto_fixture_follows_existing_syntax() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("additive")
        .join("triple.atto");
    let text = std::fs::read_to_string(&path).expect("read additive fixture");
    assert!(!text.is_empty());
    assert!(text.len() <= 64 * 1024);
    assert!(text.contains("use namespace additive;"));
    assert!(text.contains("fnc triple(int x): int"));
    assert!(text.contains("pub fnc tripled(int x): int"));
    assert!(text.contains("return x + x + x;"));
    assert!(!text.contains('\t'));
}

#[test]
fn fixture_bundle_metadata_is_preserved() {
    let bundle = load_fixture_bundle().expect("fixture");
    assert_eq!(bundle.generated_at_ms, 1_700_000_000_000);
    assert_eq!(bundle.outcomes.len(), 7);
    assert_eq!(bundle.pins.len(), 5);
    let report = build_report(&bundle).expect("report");
    assert_eq!(report.generated_at_ms, 1_700_000_000_000);
    assert_eq!(report.integrator_revision, sha('f'));
    // Windows platform is representable in a report even though Windows
    // execution itself is NOT_EXECUTED in this environment.
    let mut windows = bundle.clone();
    windows.platform = Platform::WindowsArm64;
    let report = build_report(&windows).expect("windows report");
    assert_eq!(report.platform, Platform::WindowsArm64);
    assert!(report.to_markdown().contains("windows-arm64"));
}
