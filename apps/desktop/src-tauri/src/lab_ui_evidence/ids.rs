//! Validated identifiers for UI evidence runs, sets, and artifacts.

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

const RANDOM_ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// A source of operating-system-quality bytes, injectable so ID construction is deterministic in
/// tests without allowing callers to supply path components.
pub(crate) trait RandomSource {
    fn fill_bytes(&self, output: &mut [u8]) -> Result<(), RandomError>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RandomError;

impl fmt::Display for RandomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("operating-system random source failed")
    }
}

impl std::error::Error for RandomError {}

/// The production random source; it delegates to the already pinned `getrandom` dependency.
pub(crate) struct OsRandom;

impl RandomSource for OsRandom {
    fn fill_bytes(&self, output: &mut [u8]) -> Result<(), RandomError> {
        getrandom::getrandom(output).map_err(|_| RandomError)
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct RunId(String);

impl RunId {
    /// Build a run ID from a UTC timestamp in `YYYYMMDDTHHMMSSZ` form, an optional lowercase
    /// nine-character build SHA, an explicit dirty state, and injected randomness.
    pub(crate) fn new(
        started_at_utc: &str,
        build_sha_short: Option<&str>,
        dirty: bool,
        random: &dyn RandomSource,
    ) -> Result<Self, IdError> {
        if !valid_run_timestamp(started_at_utc) {
            return Err(IdError::InvalidTimestamp);
        }
        if let Some(sha) = build_sha_short {
            if !valid_short_sha(sha) {
                return Err(IdError::InvalidBuildSha);
            }
        }

        let mut random_bytes = [0_u8; 5];
        random
            .fill_bytes(&mut random_bytes)
            .map_err(|_| IdError::RandomUnavailable)?;
        let suffix: String = random_bytes
            .iter()
            .map(|byte| RANDOM_ALPHABET[usize::from(*byte & 0x1f)] as char)
            .collect();
        let build = build_sha_short.unwrap_or("nosha");
        let dirty_part = if dirty { "-dirty" } else { "" };
        Self::parse(&format!(
            "{started_at_utc}-uie-{build}{dirty_part}-{suffix}"
        ))
    }

    pub(crate) fn parse(value: &str) -> Result<Self, IdError> {
        if !value.is_ascii() || value.len() < 16 + 5 + 5 + 1 + 5 {
            return Err(IdError::InvalidRunId);
        }
        let (timestamp, rest) = value.split_at(16);
        if !valid_run_timestamp(timestamp) || !rest.starts_with("-uie-") {
            return Err(IdError::InvalidRunId);
        }
        let payload = &rest[5..];
        let (build_and_dirty, random) = payload.rsplit_once('-').ok_or(IdError::InvalidRunId)?;
        if random.len() != 5 || !random.bytes().all(|byte| RANDOM_ALPHABET.contains(&byte)) {
            return Err(IdError::InvalidRunId);
        }
        let build = build_and_dirty
            .strip_suffix("-dirty")
            .unwrap_or(build_and_dirty);
        if build != "nosha" && !valid_short_sha(build) {
            return Err(IdError::InvalidRunId);
        }
        if build_and_dirty != build && build_and_dirty != format!("{build}-dirty") {
            return Err(IdError::InvalidRunId);
        }
        Ok(Self(value.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn build_sha_short(&self) -> Option<&str> {
        let tail = self.0.get(21..)?;
        let build_and_dirty = tail.rsplit_once('-')?.0;
        let build = build_and_dirty
            .strip_suffix("-dirty")
            .unwrap_or(build_and_dirty);
        (build != "nosha").then_some(build)
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.0.get(21..).is_some_and(|tail| {
            tail.rsplit_once('-')
                .is_some_and(|(left, _)| left.ends_with("-dirty"))
        })
    }
}

impl fmt::Display for RunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for RunId {
    type Err = IdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl Serialize for RunId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for RunId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(de::Error::custom)
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct EvidenceId {
    run_id: RunId,
    seq: u32,
}

impl EvidenceId {
    pub(crate) fn new(run_id: RunId, seq: u32) -> Result<Self, IdError> {
        if !(1..=999_999).contains(&seq) {
            return Err(IdError::InvalidSequence);
        }
        Ok(Self { run_id, seq })
    }

    pub(crate) fn parse(value: &str) -> Result<Self, IdError> {
        let (run, sequence) = value.rsplit_once(".e").ok_or(IdError::InvalidEvidenceId)?;
        if sequence.len() < 4
            || sequence.len() > 6
            || !sequence.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(IdError::InvalidEvidenceId);
        }
        let seq = sequence
            .parse::<u32>()
            .map_err(|_| IdError::InvalidEvidenceId)?;
        let run_id = RunId::parse(run).map_err(|_| IdError::InvalidEvidenceId)?;
        Self::new(run_id, seq).map_err(|_| IdError::InvalidEvidenceId)
    }

    pub(crate) fn run_id(&self) -> &RunId {
        &self.run_id
    }

    pub(crate) fn seq(&self) -> u32 {
        self.seq
    }
}

impl fmt::Display for EvidenceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.e{:04}", self.run_id, self.seq)
    }
}

impl Serialize for EvidenceId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for EvidenceId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(de::Error::custom)
    }
}

/// One monotonic, per-run sequence allocator. It never reuses a sequence after an allocation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct EvidenceSequence {
    run_id: RunId,
    next: u32,
}

impl EvidenceSequence {
    pub(crate) fn new(run_id: RunId) -> Self {
        Self { run_id, next: 1 }
    }

    pub(crate) fn next(&mut self) -> Result<EvidenceId, IdError> {
        if self.next > 999_999 {
            return Err(IdError::SequenceExhausted);
        }
        let id = EvidenceId::new(self.run_id.clone(), self.next)?;
        self.next = self.next.checked_add(1).ok_or(IdError::SequenceExhausted)?;
        Ok(id)
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) enum RoleSlug {
    DotaMonitor,
    KohborMonitor,
    SharedMonitor,
    KohborView,
}

impl RoleSlug {
    pub(crate) const ALL: [Self; 4] = [
        Self::DotaMonitor,
        Self::KohborMonitor,
        Self::SharedMonitor,
        Self::KohborView,
    ];

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::DotaMonitor => "dota-monitor",
            Self::KohborMonitor => "kohbor-monitor",
            Self::SharedMonitor => "shared-monitor",
            Self::KohborView => "kohbor-view",
        }
    }
}

impl fmt::Display for RoleSlug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for RoleSlug {
    type Err = IdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "dota-monitor" => Ok(Self::DotaMonitor),
            "kohbor-monitor" => Ok(Self::KohborMonitor),
            "shared-monitor" => Ok(Self::SharedMonitor),
            "kohbor-view" => Ok(Self::KohborView),
            _ => Err(IdError::InvalidArtifactId),
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct ArtifactId {
    evidence_id: EvidenceId,
    role: RoleSlug,
}

impl ArtifactId {
    pub(crate) fn new(evidence_id: EvidenceId, role: RoleSlug) -> Self {
        Self { evidence_id, role }
    }

    pub(crate) fn parse(value: &str) -> Result<Self, IdError> {
        let (evidence, role) = value.rsplit_once('.').ok_or(IdError::InvalidArtifactId)?;
        Ok(Self {
            evidence_id: EvidenceId::parse(evidence).map_err(|_| IdError::InvalidArtifactId)?,
            role: RoleSlug::from_str(role)?,
        })
    }

    pub(crate) fn evidence_id(&self) -> &EvidenceId {
        &self.evidence_id
    }

    pub(crate) fn role(&self) -> RoleSlug {
        self.role
    }
}

impl fmt::Display for ArtifactId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.evidence_id, self.role)
    }
}

impl Serialize for ArtifactId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ArtifactId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(de::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum IdError {
    InvalidTimestamp,
    InvalidBuildSha,
    RandomUnavailable,
    InvalidRunId,
    InvalidEvidenceId,
    InvalidArtifactId,
    InvalidSequence,
    SequenceExhausted,
}

impl fmt::Display for IdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidTimestamp => "invalid UI evidence UTC start timestamp",
            Self::InvalidBuildSha => "build SHA must be nine lowercase hexadecimal characters",
            Self::RandomUnavailable => "random suffix could not be generated",
            Self::InvalidRunId => "invalid UI evidence run id",
            Self::InvalidEvidenceId => "invalid UI evidence id",
            Self::InvalidArtifactId => "invalid UI evidence artifact id",
            Self::InvalidSequence => "evidence sequence must be between 1 and 999999",
            Self::SequenceExhausted => "evidence sequence exhausted",
        })
    }
}

impl std::error::Error for IdError {}

fn valid_run_timestamp(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 16
        && bytes[0..8].iter().all(u8::is_ascii_digit)
        && bytes[8] == b'T'
        && bytes[9..15].iter().all(u8::is_ascii_digit)
        && bytes[15] == b'Z'
}

fn valid_short_sha(value: &str) -> bool {
    value.len() == 9
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}
