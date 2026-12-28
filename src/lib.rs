//! Cross-repository qualification evidence for [Atto Studio](https://github.com/atto-studio).
//!
//! The crate owns evidence bookkeeping rather than executing the desktop IDE:
//!
//! * **Pinned revisions** — every component pin and the integrator revision
//!   must be a full 40-character lowercase git SHA. Short SHAs, branch names
//!   and tags are rejected.
//! * **Honest status classification** — raw CI records are mapped to
//!   [`Verdict::Verified`] only when a scenario actually completed with exit
//!   code `0` and a non-empty argv command. Queued, skipped, cancelled or
//!   failed-to-start records (including unavailable backends) become
//!   [`Verdict::NotExecuted`]; completed nonzero exits become
//!   [`Verdict::Failed`]. A skipped or queued record is never treated as
//!   success even if a stray exit code is present.
//! * **Smoke scenarios** — deterministic in-process file/agent/terminal
//!   concurrency checks, an incompatible protocol-version rejection check and
//!   an unavailable-backend check. These are smoke checks of the qualification
//!   harness and fixtures, not claims that the desktop application or real
//!   external backends were exercised.
//! * **Markdown reports** — deterministic tables with pins, platform,
//!   commands, artifacts and counts; `NOT_EXECUTED` is reported separately and
//!   never folded into verified totals.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

/// Evidence schema version.
pub const EVIDENCE_SCHEMA_VERSION: u32 = 1;
/// Maximum components pinned.
pub const MAX_PINS: usize = 64;
/// Maximum raw results / scenarios.
pub const MAX_RESULTS: usize = 256;
/// Maximum argv entries per command.
pub const MAX_ARGV: usize = 32;
/// Maximum bytes per argv element.
pub const MAX_ARG_BYTES: usize = 512;
/// Maximum artifacts per result.
pub const MAX_ARTIFACTS: usize = 32;
/// Maximum detail/description length.
pub const MAX_DETAIL_BYTES: usize = 512;

/// Structured integration errors; messages never include raw log contents or
/// unbounded external input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntegrationError {
    /// A field failed validation.
    InvalidInput {
        /// Field name.
        field: &'static str,
    },
    /// A revision was not a full 40-character lowercase SHA.
    InvalidRevision,
    /// A platform specifier was malformed or unsupported.
    InvalidPlatform,
    /// A component pin was missing, duplicated or malformed.
    InvalidPin {
        /// Stable reason label.
        reason: &'static str,
    },
    /// A scenario or result id was missing, duplicated or malformed.
    InvalidScenario {
        /// Stable reason label.
        reason: &'static str,
    },
    /// A result did not match the pinned revision of its component.
    RevisionMismatch,
    /// A raw outcome was internally inconsistent (for example verified with a
    /// nonzero exit code or without being executed).
    InconsistentOutcome {
        /// Stable reason label.
        reason: &'static str,
    },
    /// A bounded resource limit was exceeded.
    LimitExceeded {
        /// Limit value.
        limit: usize,
    },
    /// Fixture loading or parsing failed.
    Fixture {
        /// Stable reason label.
        reason: &'static str,
    },
    /// Filesystem failure while running a smoke scenario.
    Io {
        /// Stable operation label.
        operation: &'static str,
    },
}

impl IntegrationError {
    /// Stable machine-readable code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidInput { .. } => "INTEGRATION_INVALID_INPUT",
            Self::InvalidRevision => "INTEGRATION_INVALID_REVISION",
            Self::InvalidPlatform => "INTEGRATION_INVALID_PLATFORM",
            Self::InvalidPin { .. } => "INTEGRATION_INVALID_PIN",
            Self::InvalidScenario { .. } => "INTEGRATION_INVALID_SCENARIO",
            Self::RevisionMismatch => "INTEGRATION_REVISION_MISMATCH",
            Self::InconsistentOutcome { .. } => "INTEGRATION_INCONSISTENT_OUTCOME",
            Self::LimitExceeded { .. } => "INTEGRATION_LIMIT_EXCEEDED",
            Self::Fixture { .. } => "INTEGRATION_FIXTURE",
            Self::Io { .. } => "INTEGRATION_IO",
        }
    }
}

impl fmt::Display for IntegrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput { field } => write!(f, "{}: invalid field {field}", self.code()),
            Self::InvalidPin { reason } => write!(f, "{}: {reason}", self.code()),
            Self::InvalidScenario { reason } => write!(f, "{}: {reason}", self.code()),
            Self::InconsistentOutcome { reason } => write!(f, "{}: {reason}", self.code()),
            Self::LimitExceeded { limit } => write!(f, "{}: limit {limit}", self.code()),
            Self::Fixture { reason } => write!(f, "{}: {reason}", self.code()),
            Self::Io { operation } => write!(f, "{}: I/O during {operation}", self.code()),
            other => f.write_str(match other {
                Self::InvalidRevision => "INTEGRATION_INVALID_REVISION",
                Self::InvalidPlatform => "INTEGRATION_INVALID_PLATFORM",
                Self::RevisionMismatch => "INTEGRATION_REVISION_MISMATCH",
                Self::InvalidInput { .. }
                | Self::InvalidPin { .. }
                | Self::InvalidScenario { .. }
                | Self::InconsistentOutcome { .. }
                | Self::LimitExceeded { .. }
                | Self::Fixture { .. }
                | Self::Io { .. } => "INTEGRATION error",
            }),
        }
    }
}

impl std::error::Error for IntegrationError {}

/// Platform identifier in the qualification matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    /// macOS on Apple silicon.
    MacosArm64,
    /// macOS on Intel.
    MacosX86_64,
    /// Linux on x86-64.
    LinuxX86_64,
    /// Linux on ARM64.
    LinuxArm64,
    /// Windows on x86-64.
    WindowsX86_64,
    /// Windows on ARM64.
    WindowsArm64,
}

impl Platform {
    /// The full six-entry platform matrix.
    #[must_use]
    pub const fn matrix() -> [Self; 6] {
        [
            Self::MacosArm64,
            Self::MacosX86_64,
            Self::LinuxX86_64,
            Self::LinuxArm64,
            Self::WindowsX86_64,
            Self::WindowsArm64,
        ]
    }

    /// Host platform compiled into this build.
    #[must_use]
    pub const fn host() -> Self {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        {
            Self::MacosArm64
        }
        #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
        {
            Self::MacosX86_64
        }
        #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
        {
            Self::LinuxArm64
        }
        #[cfg(all(target_os = "linux", not(target_arch = "aarch64")))]
        {
            Self::LinuxX86_64
        }
        #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
        {
            Self::WindowsArm64
        }
        #[cfg(all(target_os = "windows", not(target_arch = "aarch64")))]
        {
            Self::WindowsX86_64
        }
    }

    /// Stable specifier such as `macos-arm64`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MacosArm64 => "macos-arm64",
            Self::MacosX86_64 => "macos-x86_64",
            Self::LinuxX86_64 => "linux-x86_64",
            Self::LinuxArm64 => "linux-arm64",
            Self::WindowsX86_64 => "windows-x86_64",
            Self::WindowsArm64 => "windows-arm64",
        }
    }

    /// Parse a platform specifier.
    ///
    /// # Errors
    ///
    /// Returns [`IntegrationError::InvalidPlatform`] for unknown values.
    pub fn parse(value: &str) -> Result<Self, IntegrationError> {
        for platform in Self::matrix() {
            if platform.as_str() == value {
                return Ok(platform);
            }
        }
        Err(IntegrationError::InvalidPlatform)
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Validate a full 40-character lowercase git revision.
///
/// # Errors
///
/// Returns [`IntegrationError::InvalidRevision`] for short SHAs, uppercase,
/// branch names and over-long strings.
pub fn validate_revision(revision: &str) -> Result<(), IntegrationError> {
    if revision.len() != 40
        || !revision
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(IntegrationError::InvalidRevision);
    }
    Ok(())
}

fn valid_component_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.' | b'/')
        })
}

fn validate_text(
    field: &'static str,
    value: &str,
    max: usize,
    allow_empty: bool,
) -> Result<(), IntegrationError> {
    if (!allow_empty && value.is_empty())
        || value.len() > max
        || value.chars().any(|ch| ch.is_control())
    {
        return Err(IntegrationError::InvalidInput { field });
    }
    Ok(())
}

fn validate_argv(command: &[String], allow_empty: bool) -> Result<(), IntegrationError> {
    if command.len() > MAX_ARGV || (!allow_empty && command.is_empty()) {
        return Err(IntegrationError::InvalidInput { field: "command" });
    }
    for arg in command {
        if arg.len() > MAX_ARG_BYTES || arg.contains('\0') {
            return Err(IntegrationError::InvalidInput { field: "command" });
        }
    }
    Ok(())
}

fn validate_relative_path(path: &str) -> Result<(), IntegrationError> {
    if path.is_empty() || path.len() > 128 || !path.is_ascii() {
        return Err(IntegrationError::InvalidInput { field: "artifact" });
    }
    if path.starts_with('/') || path.contains('\\') || path.contains(':') {
        return Err(IntegrationError::InvalidInput { field: "artifact" });
    }
    for part in path.split('/') {
        if part.is_empty()
            || part == "."
            || part == ".."
            || !part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Err(IntegrationError::InvalidInput { field: "artifact" });
        }
    }
    Ok(())
}

/// A pinned component revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentPin {
    /// Component/repository name.
    pub component: String,
    /// Full 40-character commit SHA.
    pub revision: String,
    /// Repository URL (GitHub under `atto-studio` or `atto-lang`).
    pub repository: String,
}

impl ComponentPin {
    /// Construct and validate a pin.
    ///
    /// # Errors
    ///
    /// Returns validation errors for names, full revisions and repository URLs.
    pub fn new(
        component: &str,
        revision: &str,
        repository: &str,
    ) -> Result<Self, IntegrationError> {
        let pin = Self {
            component: component.to_owned(),
            revision: revision.to_owned(),
            repository: repository.to_owned(),
        };
        pin.validate()?;
        Ok(pin)
    }

    /// Validate this pin.
    ///
    /// # Errors
    ///
    /// Returns validation errors for malformed fields.
    pub fn validate(&self) -> Result<(), IntegrationError> {
        if !valid_component_name(&self.component) {
            return Err(IntegrationError::InvalidPin {
                reason: "invalid component name",
            });
        }
        validate_revision(&self.revision)?;
        if self.repository.len() > 160
            || self.repository.chars().any(char::is_control)
            || !(self
                .repository
                .starts_with("https://github.com/atto-studio/")
                || self.repository.starts_with("https://github.com/atto-lang/"))
        {
            return Err(IntegrationError::InvalidPin {
                reason: "repository must be an atto-studio or atto-lang GitHub URL",
            });
        }
        Ok(())
    }
}

/// Scenario kinds understood by the built-in smoke executor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioKind {
    /// Concurrent file writes in separate threads.
    FileConcurrency,
    /// Validate bundled Atto language scenario fixture pair.
    AgentScenario,
    /// Concurrent terminal line buffering.
    TerminalConcurrency,
    /// Incompatible protocol major version must be rejected.
    IncompatibleService,
    /// Unavailable backend must be reported as NOT_EXECUTED.
    UnavailableBackend,
    /// Deliberate failing check for negative-control tests.
    FailingNegativeControl,
}

/// One qualification scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    /// Unique scenario id (lowercase identifier).
    pub id: String,
    /// Component this scenario exercises.
    pub component: String,
    /// Scenario behavior.
    pub kind: ScenarioKind,
    /// Bounded human description.
    pub description: String,
    /// Argv command recorded as evidence.
    pub command: Vec<String>,
}

impl Scenario {
    /// Validate scenario fields.
    ///
    /// # Errors
    ///
    /// Returns validation errors for ids, descriptions and commands.
    pub fn validate(&self) -> Result<(), IntegrationError> {
        validate_scenario_id(&self.id)?;
        if !valid_component_name(&self.component) {
            return Err(IntegrationError::InvalidScenario {
                reason: "invalid component name",
            });
        }
        validate_text("description", &self.description, MAX_DETAIL_BYTES, false)?;
        validate_argv(&self.command, false)
    }
}

fn validate_scenario_id(id: &str) -> Result<(), IntegrationError> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
    {
        return Err(IntegrationError::InvalidScenario {
            reason: "invalid scenario id",
        });
    }
    Ok(())
}

/// Raw execution state reported by a runner or CI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RawState {
    /// Process/check completed (verdict depends on exit code).
    Completed,
    /// Queued but never started.
    Queued,
    /// Explicitly skipped.
    Skipped,
    /// Cancelled before completion.
    Cancelled,
    /// Could not start (for example unavailable backend).
    FailedToStart,
}

/// Raw scenario outcome before classification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawOutcome {
    /// Scenario id.
    pub scenario_id: String,
    /// Component exercised.
    pub component: String,
    /// Full revision actually exercised.
    pub revision: String,
    /// Raw runner state.
    pub state: RawState,
    /// Exit code when a process ran.
    pub exit_code: Option<i32>,
    /// Argv command attempted.
    pub command: Vec<String>,
    /// Relative artifact paths produced.
    pub artifacts: Vec<String>,
    /// Bounded detail or unavailability reason.
    pub detail: String,
}

/// Classified outcome status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Verdict {
    /// The scenario actually completed with exit code 0.
    Verified,
    /// The scenario actually completed with a nonzero exit code.
    Failed,
    /// The scenario was queued, skipped, cancelled or could not start.
    NotExecuted,
}

impl Verdict {
    /// Uppercase label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Verified => "VERIFIED",
            Self::Failed => "FAILED",
            Self::NotExecuted => "NOT_EXECUTED",
        }
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Classify one raw outcome without trusting any pre-set status.
///
/// # Errors
///
/// Returns validation errors for malformed fields or inconsistent completed
/// records (for example completed with no exit code).
pub fn classify(raw: &RawOutcome) -> Result<Verdict, IntegrationError> {
    validate_scenario_id(&raw.scenario_id)?;
    if !valid_component_name(&raw.component) {
        return Err(IntegrationError::InvalidInput { field: "component" });
    }
    validate_revision(&raw.revision)?;
    validate_argv(&raw.command, true)?;
    validate_text("detail", &raw.detail, MAX_DETAIL_BYTES, true)?;
    if raw.artifacts.len() > MAX_ARTIFACTS {
        return Err(IntegrationError::LimitExceeded {
            limit: MAX_ARTIFACTS,
        });
    }
    for artifact in &raw.artifacts {
        validate_relative_path(artifact)?;
    }
    match raw.state {
        RawState::Queued | RawState::Skipped | RawState::Cancelled | RawState::FailedToStart => {
            Ok(Verdict::NotExecuted)
        }
        RawState::Completed => {
            validate_argv(&raw.command, false)?;
            let exit_code = raw.exit_code.ok_or(IntegrationError::InconsistentOutcome {
                reason: "completed outcome is missing an exit code",
            })?;
            if exit_code == 0 {
                Ok(Verdict::Verified)
            } else {
                Ok(Verdict::Failed)
            }
        }
    }
}

/// Classified scenario result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioResult {
    /// Scenario id.
    pub scenario_id: String,
    /// Component exercised.
    pub component: String,
    /// Full revision exercised; must match the component pin.
    pub revision: String,
    /// Classified verdict.
    pub verdict: Verdict,
    /// Exit code, only present when the scenario actually ran.
    pub exit_code: Option<i32>,
    /// Argv command attempted.
    pub command: Vec<String>,
    /// Artifacts produced.
    pub artifacts: Vec<String>,
    /// Bounded detail.
    pub detail: String,
}

/// Complete evidence bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceBundle {
    /// Evidence schema version (must be 1).
    pub schema_version: u32,
    /// Platform the evidence was produced on.
    pub platform: Platform,
    /// Full 40-character revision of the integration harness itself.
    pub integrator_revision: String,
    /// Caller-supplied generation timestamp in milliseconds.
    pub generated_at_ms: u64,
    /// Pinned component revisions.
    pub pins: Vec<ComponentPin>,
    /// Raw scenario outcomes.
    pub outcomes: Vec<RawOutcome>,
}

/// Validated qualification report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualificationReport {
    /// Schema version copied from the bundle.
    pub schema_version: u32,
    /// Platform.
    pub platform: Platform,
    /// Integrator revision (full SHA).
    pub integrator_revision: String,
    /// Generation timestamp in milliseconds.
    pub generated_at_ms: u64,
    /// Pins sorted by component name.
    pub pins: Vec<ComponentPin>,
    /// Results sorted by scenario id.
    pub results: Vec<ScenarioResult>,
}

impl QualificationReport {
    /// Count results with a given verdict.
    #[must_use]
    pub fn count(&self, verdict: Verdict) -> usize {
        self.results
            .iter()
            .filter(|result| result.verdict == verdict)
            .count()
    }

    /// Summary counts for VERIFIED, FAILED and NOT_EXECUTED.
    #[must_use]
    pub fn summary(&self) -> (usize, usize, usize) {
        (
            self.count(Verdict::Verified),
            self.count(Verdict::Failed),
            self.count(Verdict::NotExecuted),
        )
    }

    /// Render a deterministic Markdown report.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str("# Atto Studio integration qualification report\n\n");
        out.push_str(&format!("- Platform: `{}`\n", self.platform));
        out.push_str(&format!(
            "- Integrator revision: `{}`\n",
            self.integrator_revision
        ));
        out.push_str(&format!("- Evidence schema: `{}`\n", self.schema_version));
        out.push_str(&format!(
            "- Generated at (ms): `{}`\n\n",
            self.generated_at_ms
        ));
        out.push_str("## Component pins\n\n");
        out.push_str("| Component | Revision | Repository |\n");
        out.push_str("| --- | --- | --- |\n");
        for pin in &self.pins {
            out.push_str(&format!(
                "| {} | `{}` | {} |\n",
                markdown_escape(&pin.component),
                pin.revision,
                markdown_escape(&pin.repository)
            ));
        }
        out.push_str("\n## Scenarios\n\n");
        out.push_str("| Scenario | Component | Revision | Status | Exit | Command |\n");
        out.push_str("| --- | --- | --- | --- | --- | --- |\n");
        for result in &self.results {
            let exit = result
                .exit_code
                .map_or_else(|| "-".to_owned(), |code| code.to_string());
            out.push_str(&format!(
                "| {} | {} | `{}` | **{}** | {} | `{}` |\n",
                markdown_escape(&result.scenario_id),
                markdown_escape(&result.component),
                result.revision,
                result.verdict.label(),
                exit,
                markdown_escape(&result.command.join(" "))
            ));
        }
        let (verified, failed, not_executed) = self.summary();
        out.push_str(&format!(
            "\n**Summary:** VERIFIED {verified}, FAILED {failed}, NOT_EXECUTED {not_executed}.\n\n"
        ));
        out.push_str("### Details\n\n");
        for result in &self.results {
            out.push_str(&format!(
                "- `{}` — **{}**: {}",
                result.scenario_id,
                result.verdict.label(),
                markdown_escape(&result.detail)
            ));
            if !result.artifacts.is_empty() {
                out.push_str("; artifacts: ");
                for (index, artifact) in result.artifacts.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&format!("`{artifact}`"));
                }
            }
            out.push('\n');
        }
        out.push_str(
            "\nNOT_EXECUTED results are never counted as VERIFIED. This report covers only the \
listed smoke scenarios on the stated platform and does not claim coverage of unexecuted \
platforms, backends or release artifacts.\n",
        );
        out
    }
}

fn markdown_escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('`', "\\`")
        .replace(['\n', '\r'], " ")
}

/// Validate a bundle and classify all outcomes into a report.
///
/// # Errors
///
/// Returns validation, pin, revision and outcome consistency errors.
pub fn build_report(bundle: &EvidenceBundle) -> Result<QualificationReport, IntegrationError> {
    if bundle.schema_version != EVIDENCE_SCHEMA_VERSION {
        return Err(IntegrationError::InvalidInput {
            field: "schema_version",
        });
    }
    if bundle.pins.is_empty() || bundle.pins.len() > MAX_PINS {
        return Err(IntegrationError::LimitExceeded { limit: MAX_PINS });
    }
    if bundle.outcomes.len() > MAX_RESULTS {
        return Err(IntegrationError::LimitExceeded { limit: MAX_RESULTS });
    }
    validate_revision(&bundle.integrator_revision)?;
    let mut pins: BTreeMap<&str, &ComponentPin> = BTreeMap::new();
    for pin in &bundle.pins {
        pin.validate()?;
        if pins.insert(pin.component.as_str(), pin).is_some() {
            return Err(IntegrationError::InvalidPin {
                reason: "duplicate component pin",
            });
        }
    }
    let mut seen_scenarios = BTreeSet::new();
    let mut results = Vec::with_capacity(bundle.outcomes.len());
    for raw in &bundle.outcomes {
        let verdict = classify(raw)?;
        if !seen_scenarios.insert(raw.scenario_id.clone()) {
            return Err(IntegrationError::InvalidScenario {
                reason: "duplicate scenario id",
            });
        }
        let pin = pins
            .get(raw.component.as_str())
            .ok_or(IntegrationError::InvalidPin {
                reason: "scenario references unpinned component",
            })?;
        if raw.revision != pin.revision {
            return Err(IntegrationError::RevisionMismatch);
        }
        if raw.state != RawState::Completed && raw.exit_code.is_some() {
            return Err(IntegrationError::InconsistentOutcome {
                reason: "queued or skipped result must not carry an exit code",
            });
        }
        results.push(ScenarioResult {
            scenario_id: raw.scenario_id.clone(),
            component: raw.component.clone(),
            revision: raw.revision.clone(),
            verdict,
            exit_code: raw.exit_code,
            command: raw.command.clone(),
            artifacts: raw.artifacts.clone(),
            detail: raw.detail.clone(),
        });
    }
    results.sort_by(|left, right| left.scenario_id.cmp(&right.scenario_id));
    let mut sorted_pins: Vec<ComponentPin> = bundle.pins.clone();
    sorted_pins.sort_by(|left, right| left.component.cmp(&right.component));
    Ok(QualificationReport {
        schema_version: bundle.schema_version,
        platform: bundle.platform,
        integrator_revision: bundle.integrator_revision.clone(),
        generated_at_ms: bundle.generated_at_ms,
        pins: sorted_pins,
        results,
    })
}

/// Execute scenarios through a caller-supplied runner and produce a report.
///
/// The runner receives the validated scenario, its pin and the platform, and
/// returns a raw outcome. Revision mismatch and validation still fail closed.
///
/// # Errors
///
/// Returns validation errors, I/O from the built-in runner is not used here,
/// and report validation errors.
pub fn run_with_executor<F>(
    scenarios: &[Scenario],
    pins: &[ComponentPin],
    platform: Platform,
    integrator_revision: &str,
    generated_at_ms: u64,
    mut executor: F,
) -> Result<QualificationReport, IntegrationError>
where
    F: FnMut(&Scenario, &ComponentPin, Platform) -> RawOutcome,
{
    if scenarios.len() > MAX_RESULTS {
        return Err(IntegrationError::LimitExceeded { limit: MAX_RESULTS });
    }
    let mut pin_map: BTreeMap<String, ComponentPin> = BTreeMap::new();
    for pin in pins {
        pin.validate()?;
        if pin_map.insert(pin.component.clone(), pin.clone()).is_some() {
            return Err(IntegrationError::InvalidPin {
                reason: "duplicate component pin",
            });
        }
    }
    let mut outcomes = Vec::with_capacity(scenarios.len());
    for scenario in scenarios {
        scenario.validate()?;
        let pin = pin_map
            .get(&scenario.component)
            .ok_or(IntegrationError::InvalidPin {
                reason: "scenario references unpinned component",
            })?;
        outcomes.push(executor(scenario, pin, platform));
    }
    build_report(&EvidenceBundle {
        schema_version: EVIDENCE_SCHEMA_VERSION,
        platform,
        integrator_revision: integrator_revision.to_owned(),
        generated_at_ms,
        pins: pins.to_vec(),
        outcomes,
    })
}

/// Default smoke scenarios used by the fixture evidence helper.
#[must_use]
pub fn default_scenarios() -> Vec<Scenario> {
    vec![
        Scenario {
            id: "agent-smoke".to_owned(),
            component: "atto-agent.rs".to_owned(),
            kind: ScenarioKind::AgentScenario,
            description: "Load bundled Atto scenario fixture pair".to_owned(),
            command: vec![
                "atto-integration".to_owned(),
                "smoke".to_owned(),
                "agent".to_owned(),
            ],
        },
        Scenario {
            id: "backend-unavailable".to_owned(),
            component: "atto-harness.rs".to_owned(),
            kind: ScenarioKind::UnavailableBackend,
            description: "Unavailable backend is reported as NOT_EXECUTED".to_owned(),
            command: vec![
                "atto-integration".to_owned(),
                "smoke".to_owned(),
                "backend".to_owned(),
            ],
        },
        Scenario {
            id: "file-concurrency".to_owned(),
            component: "atto-studio.rs".to_owned(),
            kind: ScenarioKind::FileConcurrency,
            description: "Concurrent writes to distinct files are preserved".to_owned(),
            command: vec![
                "atto-integration".to_owned(),
                "smoke".to_owned(),
                "files".to_owned(),
            ],
        },
        Scenario {
            id: "protocol-incompatible-version".to_owned(),
            component: "atto-studio-protocol.rs".to_owned(),
            kind: ScenarioKind::IncompatibleService,
            description: "Incompatible protocol major version is rejected".to_owned(),
            command: vec![
                "atto-integration".to_owned(),
                "smoke".to_owned(),
                "protocol".to_owned(),
            ],
        },
        Scenario {
            id: "terminal-concurrency".to_owned(),
            component: "atto-studio.rs".to_owned(),
            kind: ScenarioKind::TerminalConcurrency,
            description: "Concurrent terminal line output is preserved".to_owned(),
            command: vec![
                "atto-integration".to_owned(),
                "smoke".to_owned(),
                "terminal".to_owned(),
            ],
        },
    ]
}

/// Execute the built-in smoke scenarios and build a report.
///
/// # Errors
///
/// Returns validation errors or I/O errors from the smoke scenarios.
pub fn run_qualification(
    scenarios: &[Scenario],
    pins: &[ComponentPin],
    platform: Platform,
    integrator_revision: &str,
    generated_at_ms: u64,
) -> Result<QualificationReport, IntegrationError> {
    run_with_executor(
        scenarios,
        pins,
        platform,
        integrator_revision,
        generated_at_ms,
        run_builtin,
    )
}

fn raw_outcome(
    scenario: &Scenario,
    pin: &ComponentPin,
    state: RawState,
    exit_code: Option<i32>,
    detail: &str,
) -> RawOutcome {
    RawOutcome {
        scenario_id: scenario.id.clone(),
        component: pin.component.clone(),
        revision: pin.revision.clone(),
        state,
        exit_code,
        command: scenario.command.clone(),
        artifacts: Vec::new(),
        detail: detail.to_owned(),
    }
}

/// Execute one scenario with the deterministic in-process smoke executor.
///
/// # Errors
///
/// Returns I/O errors for temporary file creation or fixture reads.
pub fn run_builtin(scenario: &Scenario, pin: &ComponentPin, platform: Platform) -> RawOutcome {
    match scenario.kind {
        ScenarioKind::FileConcurrency => match smoke_file_concurrency() {
            Ok(()) => raw_outcome(
                scenario,
                pin,
                RawState::Completed,
                Some(0),
                &format!("file concurrency verified on {platform}"),
            ),
            Err(error) => raw_outcome(
                scenario,
                pin,
                RawState::Completed,
                Some(1),
                &format!("file concurrency failed: {}", error.code()),
            ),
        },
        ScenarioKind::AgentScenario => match smoke_agent_fixture() {
            Ok(()) => raw_outcome(
                scenario,
                pin,
                RawState::Completed,
                Some(0),
                "bundled Atto scenario fixtures loaded and structurally checked",
            ),
            Err(error) => raw_outcome(
                scenario,
                pin,
                RawState::Completed,
                Some(1),
                &format!("agent fixture check failed: {}", error.code()),
            ),
        },
        ScenarioKind::TerminalConcurrency => match smoke_terminal_concurrency() {
            Ok(()) => raw_outcome(
                scenario,
                pin,
                RawState::Completed,
                Some(0),
                &format!("terminal concurrency verified on {platform}"),
            ),
            Err(error) => raw_outcome(
                scenario,
                pin,
                RawState::Completed,
                Some(1),
                &format!("terminal concurrency failed: {}", error.code()),
            ),
        },
        ScenarioKind::IncompatibleService => {
            let rejected = match protocol_compatible("1.0", "2.0") {
                Ok(value) => !value,
                Err(_) => false,
            };
            if rejected {
                raw_outcome(
                    scenario,
                    pin,
                    RawState::Completed,
                    Some(0),
                    "incompatible protocol major version rejected",
                )
            } else {
                raw_outcome(
                    scenario,
                    pin,
                    RawState::Completed,
                    Some(1),
                    "incompatible protocol major version was not rejected",
                )
            }
        }
        ScenarioKind::UnavailableBackend => raw_outcome(
            scenario,
            pin,
            RawState::FailedToStart,
            None,
            "backend unavailable; scenario not executed",
        ),
        ScenarioKind::FailingNegativeControl => raw_outcome(
            scenario,
            pin,
            RawState::Completed,
            Some(1),
            "negative control exited nonzero",
        ),
    }
}

/// Check whether a component `major.minor` protocol version is compatible with
/// the host `major.minor` version.
///
/// # Errors
///
/// Returns [`IntegrationError::InvalidInput`] for malformed versions.
pub fn protocol_compatible(host: &str, component: &str) -> Result<bool, IntegrationError> {
    fn parse(value: &str) -> Result<(u32, u32), IntegrationError> {
        let mut parts = value.split('.');
        let major = parts
            .next()
            .and_then(|part| part.parse::<u32>().ok())
            .ok_or(IntegrationError::InvalidInput {
                field: "protocol_version",
            })?;
        let minor = parts
            .next()
            .and_then(|part| part.parse::<u32>().ok())
            .ok_or(IntegrationError::InvalidInput {
                field: "protocol_version",
            })?;
        if parts.next().is_some() {
            return Err(IntegrationError::InvalidInput {
                field: "protocol_version",
            });
        }
        Ok((major, minor))
    }
    let (host_major, host_minor) = parse(host)?;
    let (component_major, component_minor) = parse(component)?;
    Ok(component_major == host_major && component_minor <= host_minor)
}

fn temp_dir(tag: &str) -> Result<PathBuf, IntegrationError> {
    let dir = std::env::temp_dir().join(format!(
        "atto-integration-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).map_err(|_| IntegrationError::Io {
        operation: "create smoke directory",
    })?;
    Ok(dir)
}

fn smoke_file_concurrency() -> Result<(), IntegrationError> {
    let dir = temp_dir("files")?;
    let mut handles = Vec::new();
    for index in 0..4u32 {
        let path = dir.join(format!("worker-{index}.txt"));
        handles.push(std::thread::spawn(
            move || -> Result<(), IntegrationError> {
                let content = format!("worker {index} payload\n").repeat(16);
                std::fs::write(&path, content.as_bytes()).map_err(|_| IntegrationError::Io {
                    operation: "write concurrent file",
                })
            },
        ));
    }
    for handle in handles {
        handle.join().map_err(|_| IntegrationError::Io {
            operation: "join worker",
        })??;
    }
    for index in 0..4u32 {
        let path = dir.join(format!("worker-{index}.txt"));
        let actual = std::fs::read_to_string(&path).map_err(|_| IntegrationError::Io {
            operation: "read concurrent file",
        })?;
        let expected = format!("worker {index} payload\n").repeat(16);
        if actual != expected {
            return Err(IntegrationError::Io {
                operation: "verify concurrent file",
            });
        }
    }
    Ok(())
}

fn smoke_agent_fixture() -> Result<(), IntegrationError> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("atto");
    for (file, needles) in [
        ("app.atto", vec!["use namespace app;", "math.double"]),
        ("math.atto", vec!["use namespace math;", "pub fnc double"]),
    ] {
        let path = root.join(file);
        let text = std::fs::read_to_string(&path).map_err(|_| IntegrationError::Io {
            operation: "read atto scenario fixture",
        })?;
        if text.is_empty() || text.len() > 64 * 1024 {
            return Err(IntegrationError::Fixture {
                reason: "atto fixture empty or oversized",
            });
        }
        for needle in needles {
            if !text.contains(needle) {
                return Err(IntegrationError::Fixture {
                    reason: "atto fixture missing expected declaration",
                });
            }
        }
    }
    Ok(())
}

fn smoke_terminal_concurrency() -> Result<(), IntegrationError> {
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let mut handles = Vec::new();
    for index in 0..4u32 {
        let lines = Arc::clone(&lines);
        handles.push(std::thread::spawn(
            move || -> Result<(), IntegrationError> {
                for line in 0..8u32 {
                    let mut guard = lines.lock().map_err(|_| IntegrationError::Io {
                        operation: "lock terminal buffer",
                    })?;
                    guard.push(format!("session-{index}:line-{line}"));
                }
                Ok(())
            },
        ));
    }
    for handle in handles {
        handle.join().map_err(|_| IntegrationError::Io {
            operation: "join terminal worker",
        })??;
    }
    let mut guard = lines.lock().map_err(|_| IntegrationError::Io {
        operation: "lock terminal buffer",
    })?;
    guard.sort();
    let unique: BTreeSet<&String> = guard.iter().collect();
    if guard.len() != 32 || unique.len() != 32 {
        return Err(IntegrationError::Io {
            operation: "verify terminal buffer",
        });
    }
    Ok(())
}

/// Load bundled smoke scenarios and pins from `fixtures/evidence/smoke.json`.
///
/// # Errors
///
/// Returns fixture or validation errors.
pub fn load_fixture_bundle() -> Result<EvidenceBundle, IntegrationError> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("evidence")
        .join("smoke.json");
    let bytes = std::fs::read(&path).map_err(|_| IntegrationError::Fixture {
        reason: "cannot read smoke evidence fixture",
    })?;
    if bytes.len() > 1024 * 1024 {
        return Err(IntegrationError::Fixture {
            reason: "smoke evidence fixture too large",
        });
    }
    let bundle: EvidenceBundle =
        serde_json::from_slice(&bytes).map_err(|_| IntegrationError::Fixture {
            reason: "smoke evidence fixture is not valid JSON",
        })?;
    Ok(bundle)
}
