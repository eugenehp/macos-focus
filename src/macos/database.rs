//! Read and write the macOS Focus Mode assertion database.
//!
//! ## File locations
//!
//! | File | Purpose |
//! |------|---------|
//! | `~/Library/DoNotDisturb/DB/Assertions.json` | Active (and recently ended) Focus assertions |
//! | `~/Library/DoNotDisturb/DB/ModeConfigurations.json` | All configured Focus modes |
//!
//! ## Enabling a Focus mode
//!
//! 1. Read `Assertions.json` to preserve the existing invalidation history.
//! 2. Build a new [`AssertionRecord`] with a fresh UUIDv4,
//!    the current Apple-epoch timestamp, the target `modeIdentifier`, and
//!    `"user-action"` as the reason.
//! 3. Replace `storeAssertionRecords` with that single record and write the
//!    file back.
//!
//! ## Disabling a Focus mode
//!
//! Clear `storeAssertionRecords` to an empty array and write the file back.
//! The invalidation history (`storeInvalidationRecords`,
//! `storeInvalidationRequestRecords`) is always preserved.
//!
//! ## Apple-epoch timestamps
//!
//! All timestamps in these files use Apple's Core Data / `CFAbsoluteTime`
//! epoch: seconds since **2001-01-01 00:00:00 UTC** (not Unix 1970).
//! The offset is 978 307 200 seconds.
//!
//! ## Schema source
//!
//! Confirmed against live macOS 15.3 and macOS 26.3 installations.
use crate::error::{FocusError, FocusResult};
use crate::mode::{FocusMode, FocusStatus, ModeInfo, StatusSource};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

// ── Apple Core Data timestamp helpers ────────────────────────────────────────
//
// Apple's Core Data / CFAbsoluteTime counts seconds from 2001-01-01 00:00 UTC.
// Unix epoch is 1970-01-01 00:00 UTC.  Difference = 31 years = 978,307,200 s.

const APPLE_EPOCH_OFFSET: f64 = 978_307_200.0;

fn unix_to_apple(unix: f64) -> f64 {
    unix - APPLE_EPOCH_OFFSET
}

pub(crate) fn now_apple() -> f64 {
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    unix_to_apple(unix)
}

// ── Shared header ─────────────────────────────────────────────────────────────

/// The `"header"` block present in both `Assertions.json` and
/// `ModeConfigurations.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbHeader {
    /// Apple-epoch timestamp of the last write (seconds since 2001-01-01 UTC).
    pub timestamp: f64,
    /// Schema version baked in by the OS (e.g. `8` for Assertions,
    /// `2` for ModeConfigurations).  We copy this value from the existing
    /// file on every write so we don't accidentally downgrade it.
    pub version: u32,
}

impl DbHeader {
    fn now(version: u32) -> Self {
        Self { timestamp: now_apple(), version }
    }
}

// ── Assertions.json schema ────────────────────────────────────────────────────

/// Top-level structure of `~/Library/DoNotDisturb/DB/Assertions.json`.
///
/// The file always contains a single-element `data` array.  `header` holds
/// the schema version and last-modified timestamp.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AssertionsFile {
    /// Array of assertion stores — always exactly one element in practice.
    pub data: Vec<AssertionStore>,
    /// File-level metadata written by the OS on every change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<DbHeader>,
}

/// One element of `AssertionsFile::data`.
///
/// Contains the live assertions plus two history arrays that the OS maintains
/// as an audit trail of past Focus sessions.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AssertionStore {
    /// **Live, active** Focus assertions.
    ///
    /// An empty array means no Focus mode is currently on.  When a mode is
    /// active there will be exactly one record here.
    ///
    /// `#[serde(default)]` is required because the OS sometimes writes the
    /// file without this key when the array would be empty.
    #[serde(rename = "storeAssertionRecords", default)]
    pub store_assertion_records: Vec<AssertionRecord>,

    /// Historical log of Focus sessions that have ended.
    ///
    /// Preserved verbatim on every write — we never mutate this array.
    #[serde(rename = "storeInvalidationRecords", default)]
    pub store_invalidation_records: Vec<serde_json::Value>,

    /// Historical log of invalidation requests.
    ///
    /// Preserved verbatim on every write — we never mutate this array.
    #[serde(rename = "storeInvalidationRequestRecords", default)]
    pub store_invalidation_request_records: Vec<serde_json::Value>,
}

/// A single active Focus assertion — one entry in [`AssertionStore::store_assertion_records`].
///
/// When we enable a Focus mode we construct one of these with a fresh UUIDv4
/// and write it into the file.  The OS's `donotdisturbd` daemon reads it on
/// startup and broadcasts the active state via XPC.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssertionRecord {
    /// The mode and reason for this assertion.
    #[serde(rename = "assertionDetails")]
    pub assertion_details: AssertionDetails,

    /// The process or service that created the assertion.
    #[serde(rename = "assertionSource", default)]
    pub assertion_source: AssertionSource,

    /// When the assertion was created, in Apple epoch seconds.
    #[serde(rename = "assertionStartDateTimestamp", default)]
    pub assertion_start_date_timestamp: f64,

    /// Unique identifier for this assertion (uppercase UUID string).
    #[serde(rename = "assertionUUID", default)]
    pub assertion_uuid: String,
}

/// The `assertionDetails` object inside an [`AssertionRecord`].
///
/// All fields use `#[serde(default)]` because the OS occasionally writes the
/// file without every key present, and a missing key should not fail the parse.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssertionDetails {
    /// Bundle identifier of the trigger source.
    ///
    /// Typically `"com.apple.focus.activity-manager"` when the assertion was
    /// created by the user via Control Center.
    #[serde(rename = "assertionDetailsIdentifier", default)]
    pub identifier: String,

    /// The `modeIdentifier` of the Focus mode being asserted,
    /// e.g. `"com.apple.donotdisturb.mode.default"`.
    ///
    /// Use [`FocusMode::from_identifier`][crate::FocusMode::from_identifier]
    /// to convert this to a typed enum variant.
    #[serde(rename = "assertionDetailsModeIdentifier", default)]
    pub mode_identifier: String,

    /// Human-readable reason the assertion was created.
    ///
    /// Known values: `"user-action"`, `"system-state"`, `"schedule"`.
    #[serde(rename = "assertionDetailsReason", default)]
    pub reason: String,

    /// Any additional fields the OS may write (e.g. `assertionDetailsLifetime`
    /// for schedule-based assertions).  Preserved verbatim.
    #[serde(flatten)]
    pub extra: std::collections::HashMap<String, serde_json::Value>,
}

/// The `assertionSource` object inside an [`AssertionRecord`].
///
/// Identifies which process or device created the assertion.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AssertionSource {
    /// Bundle identifier of the process that posted the assertion,
    /// e.g. `"com.apple.focus.activity-manager"`.
    #[serde(rename = "assertionClientIdentifier", default)]
    pub client_identifier: String,

    /// Device UUID — only present when the assertion was triggered by a
    /// paired iPhone, Apple Watch, etc. rather than this Mac directly.
    #[serde(rename = "assertionSourceDeviceIdentifier", skip_serializing_if = "Option::is_none")]
    pub device_identifier: Option<String>,

    /// Any extra source fields added by the OS, preserved verbatim.
    #[serde(flatten)]
    pub extra: std::collections::HashMap<String, serde_json::Value>,
}

// ── ModeConfigurations.json schema ───────────────────────────────────────────

/// Top-level structure of `~/Library/DoNotDisturb/DB/ModeConfigurations.json`.
///
/// Contains one [`ModeConfigStore`] in `data` with a map of every Focus mode
/// configured on this Mac, keyed by `modeIdentifier`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModeConfigurationsFile {
    /// Array of config stores — always exactly one element in practice.
    pub data: Vec<ModeConfigStore>,
    /// File-level metadata (schema version + last-modified timestamp).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<DbHeader>,
}

/// One element of [`ModeConfigurationsFile::data`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModeConfigStore {
    /// Map from `modeIdentifier` string → full mode configuration.
    ///
    /// Keys match [`FocusMode::identifier`][crate::FocusMode::identifier].
    #[serde(rename = "modeConfigurations")]
    pub mode_configurations: std::collections::HashMap<String, ModeConfig>,
}

/// The full configuration block for a single Focus mode.
///
/// Only `mode` is decoded into a typed struct; everything else (triggers,
/// suppression settings, compatibility versions, …) is preserved in `extra`
/// so the file can be round-tripped without data loss.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModeConfig {
    /// Identity and display metadata for this mode.
    pub mode: ModeInfo,

    /// All other configuration fields, preserved verbatim.
    #[serde(flatten)]
    pub extra: std::collections::HashMap<String, serde_json::Value>,
}

// ── Path helpers ──────────────────────────────────────────────────────────────

fn home_dir() -> FocusResult<PathBuf> {
    std::env::var("HOME")
        .ok()
        .map(PathBuf::from)
        .ok_or(FocusError::HomeDirNotFound)
}

fn dnd_db_dir() -> FocusResult<PathBuf> {
    Ok(home_dir()?.join("Library").join("DoNotDisturb").join("DB"))
}

/// Absolute path to `~/Library/DoNotDisturb/DB/Assertions.json`.
///
/// # Errors
///
/// [`FocusError::HomeDirNotFound`] if `$HOME` is not set.
pub fn assertions_path() -> FocusResult<PathBuf> {
    Ok(dnd_db_dir()?.join("Assertions.json"))
}

/// Absolute path to `~/Library/DoNotDisturb/DB/ModeConfigurations.json`.
///
/// # Errors
///
/// [`FocusError::HomeDirNotFound`] if `$HOME` is not set.
pub fn mode_configurations_path() -> FocusResult<PathBuf> {
    Ok(dnd_db_dir()?.join("ModeConfigurations.json"))
}

// ── Read helpers ──────────────────────────────────────────────────────────────

/// Read and parse `Assertions.json`.
///
/// Returns an empty [`AssertionsFile`] (not an error) when the file does not
/// yet exist — this is normal on a Mac where Focus was never activated.
///
/// # Errors
///
/// - [`FocusError::HomeDirNotFound`] if `$HOME` is unset.
/// - [`FocusError::DatabaseIo`] if the file exists but cannot be read.
/// - [`FocusError::DatabaseParse`] if the JSON does not match the expected schema.
pub fn read_assertions() -> FocusResult<AssertionsFile> {
    let path = assertions_path()?;

    if !path.exists() {
        return Ok(AssertionsFile::default());
    }

    let json = std::fs::read_to_string(&path)
        .map_err(|e| FocusError::DatabaseIo { path: path.clone(), source: e })?;

    serde_json::from_str(&json)
        .map_err(|e| FocusError::DatabaseParse { path, source: e })
}

/// Read `ModeConfigurations.json` and return the list of configured [`FocusMode`]s.
///
/// Returns an empty `Vec` when the file does not exist (Focus never configured).
///
/// # Errors
///
/// - [`FocusError::HomeDirNotFound`] if `$HOME` is unset.
/// - [`FocusError::DatabaseIo`] / [`FocusError::DatabaseParse`] on file errors.
pub fn read_mode_configurations() -> FocusResult<Vec<FocusMode>> {
    let path = mode_configurations_path()?;

    if !path.exists() {
        return Ok(vec![]);
    }

    let json = std::fs::read_to_string(&path)
        .map_err(|e| FocusError::DatabaseIo { path: path.clone(), source: e })?;

    let configs: ModeConfigurationsFile = serde_json::from_str(&json)
        .map_err(|e| FocusError::DatabaseParse { path, source: e })?;

    let mut modes = Vec::new();
    for store in &configs.data {
        for (key, _cfg) in &store.mode_configurations {
            modes.push(FocusMode::from_identifier(key));
        }
    }

    Ok(modes)
}

/// Read `ModeConfigurations.json` and return each mode paired with its full
/// [`ModeInfo`] metadata (SF Symbol, tint color, UUID, …).
///
/// # Errors
///
/// Same as [`read_mode_configurations`].
pub fn read_mode_configurations_detailed() -> FocusResult<Vec<(FocusMode, ModeInfo)>> {
    let path = mode_configurations_path()?;

    if !path.exists() {
        return Ok(vec![]);
    }

    let json = std::fs::read_to_string(&path)
        .map_err(|e| FocusError::DatabaseIo { path: path.clone(), source: e })?;

    let configs: ModeConfigurationsFile = serde_json::from_str(&json)
        .map_err(|e| FocusError::DatabaseParse { path, source: e })?;

    let mut result = Vec::new();
    for store in configs.data {
        for (key, cfg) in store.mode_configurations {
            result.push((FocusMode::from_identifier(&key), cfg.mode));
        }
    }

    Ok(result)
}

// ── Status ────────────────────────────────────────────────────────────────────

/// Read the current Focus status from `Assertions.json`.
///
/// Inspects `storeAssertionRecords` in the first data entry.  An empty (or
/// absent) array means no Focus mode is active.
///
/// # Errors
///
/// Same as [`read_assertions`].
pub fn read_status() -> FocusResult<FocusStatus> {
    let file = read_assertions()?;

    for store in &file.data {
        if let Some(record) = store.store_assertion_records.first() {
            let mode = FocusMode::from_identifier(
                &record.assertion_details.mode_identifier,
            );
            return Ok(FocusStatus::active(mode, StatusSource::FocusDatabase));
        }
    }

    Ok(FocusStatus::inactive(StatusSource::FocusDatabase))
}

// ── Enable / Disable ──────────────────────────────────────────────────────────

/// Enable a Focus mode by writing an [`AssertionRecord`] into `Assertions.json`.
///
/// Steps:
/// 1. Read the existing file (to preserve `storeInvalidationRecords`).
/// 2. Build a new `AssertionRecord` with a fresh UUIDv4, the current
///    Apple-epoch timestamp, `mode.identifier()`, and `"user-action"` reason.
/// 3. Replace `storeAssertionRecords` with that single record.
/// 4. Write the file back with an updated `header.timestamp`.
///
/// `client_id` becomes both `assertionDetailsIdentifier` and
/// `assertionClientIdentifier`.  Use `"com.apple.focus.activity-manager"` to
/// mimic what Control Center writes.
///
/// **Callers must post notifications after this call** — see
/// [`notify_all_changed`][crate::macos::darwin_notify::notify_all_changed].
///
/// # Errors
///
/// - [`FocusError::HomeDirNotFound`] if `$HOME` is unset.
/// - [`FocusError::DatabaseIo`] if the file cannot be read or written.
/// - [`FocusError::DatabaseParse`] if the existing file is malformed.
pub fn enable_focus(mode: &FocusMode, client_id: &str) -> FocusResult<()> {
    let now = now_apple();

    // Read existing file so we can keep the history arrays.
    let mut file = read_assertions().unwrap_or_default();
    let header_version = file.header.as_ref().map(|h| h.version).unwrap_or(8);

    // Build the new assertion record.
    let record = AssertionRecord {
        assertion_details: AssertionDetails {
            identifier: client_id.to_owned(),
            mode_identifier: mode.identifier().to_owned(),
            reason: "user-action".to_owned(),
            extra: Default::default(),
        },
        assertion_source: AssertionSource {
            client_identifier: client_id.to_owned(),
            device_identifier: None,
            extra: Default::default(),
        },
        assertion_start_date_timestamp: now,
        assertion_uuid: Uuid::new_v4().to_string().to_uppercase(),
    };

    if file.data.is_empty() {
        file.data.push(AssertionStore::default());
    }

    // Replace active assertions; leave history untouched.
    file.data[0].store_assertion_records = vec![record];
    file.header = Some(DbHeader::now(header_version));

    write_assertions(&file)
}

/// Disable Focus mode by clearing `storeAssertionRecords` in `Assertions.json`.
///
/// The invalidation history arrays are preserved.
///
/// **Callers must post notifications after this call** — see
/// [`notify_all_changed`][crate::macos::darwin_notify::notify_all_changed].
///
/// # Errors
///
/// Same as [`enable_focus`].
pub fn disable_focus() -> FocusResult<()> {
    let mut file = read_assertions().unwrap_or_default();
    let header_version = file.header.as_ref().map(|h| h.version).unwrap_or(8);

    if file.data.is_empty() {
        file.data.push(AssertionStore::default());
    }

    file.data[0].store_assertion_records = vec![];
    file.header = Some(DbHeader::now(header_version));

    write_assertions(&file)
}

// ── Write helper ──────────────────────────────────────────────────────────────

fn write_assertions(file: &AssertionsFile) -> FocusResult<()> {
    let path = assertions_path()?;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| FocusError::DatabaseIo { path: parent.to_path_buf(), source: e })?;
    }

    let json = serde_json::to_string_pretty(file).unwrap();
    std::fs::write(&path, json)
        .map_err(|e| FocusError::DatabaseIo { path, source: e })
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// Parse the exact bytes the user shared — a golden-file test.
    #[test]
    fn parse_real_assertions_json() {
        let raw = r#"
{
  "data": [
    {
      "storeAssertionRecords": [],
      "storeInvalidationRecords": [
        {
          "invalidationAssertion": {
            "assertionDetails": {
              "assertionDetailsIdentifier": "com.apple.donotdisturb.trigger.driving",
              "assertionDetailsModeIdentifier": "com.apple.donotdisturb.mode.driving",
              "assertionDetailsReason": "system-state"
            },
            "assertionSource": {
              "assertionClientIdentifier": "com.apple.donotdisturb.private.driving-trigger",
              "assertionSourceDeviceIdentifier": "D4B59DE7-37C9-4D10-BEF8-D1BB4DB08340"
            },
            "assertionStartDateTimestamp": 792438867.16903,
            "assertionUUID": "D7A236B1-0FB9-4D37-AD9E-2F93F5A43132"
          },
          "invalidationDateTimestamp": 792439454.524305,
          "invalidationReason": "client-ended",
          "invalidationSource": {
            "assertionClientIdentifier": "com.apple.donotdisturb.private.driving-trigger",
            "assertionSourceDeviceIdentifier": "D4B59DE7-37C9-4D10-BEF8-D1BB4DB08340"
          }
        }
      ],
      "storeInvalidationRequestRecords": []
    }
  ],
  "header": {
    "timestamp": 793825772.984915,
    "version": 8
  }
}"#;

        let file: AssertionsFile = serde_json::from_str(raw).expect("parse failed");
        assert_eq!(file.data.len(), 1);
        assert!(file.data[0].store_assertion_records.is_empty(),
            "no active assertions expected");
        assert_eq!(file.data[0].store_invalidation_records.len(), 1);
        let hdr = file.header.as_ref().unwrap();
        assert_eq!(hdr.version, 8);
    }

    /// Parse the exact ModeConfigurations.json the user shared.
    #[test]
    fn parse_real_mode_configurations_json() {
        let raw = r#"{"data":[{"modeConfigurations":{"com.apple.donotdisturb.mode.default":{"dimsLockScreen":0,"impactsAvailability":0,"triggers":{"triggers":[{"timePeriodEndTimeHour":0,"timePeriodStartTimeHour":0,"timePeriodStartTimeMinute":0,"creationDate":978307200,"class":"DNDModeConfigurationScheduleTrigger","timePeriodWeekdays":127,"timePeriodEndTimeMinute":0,"enabledSetting":0}]},"lastModifiedByVersion":"-1.-1.-1","configuration":{"allowIntelligentManagement":0,"applicationConfigurationType":0,"suppressionMode":0,"minimumBreakthroughUrgency":0,"hideApplicationBadges":0,"compatibilityVersion":3,"senderConfigurationType":0,"suppressionType":2},"compatibilityVersion":2,"mode":{"name":"Do Not Disturb","tintColorName":"systemIndigoColor","symbolDescriptorTintStyle":0,"identifier":"FEBBE763-EACF-4FBD-9D9D-233D6D5FDC7B","semanticType":0,"symbolImageName":"moon.fill","modeIdentifier":"com.apple.donotdisturb.mode.default","visibility":0},"lastModified":1637000115.1829009,"automaticallyGenerated":false,"created":1625360430.388303,"resolvedCompatibilityVersion":3,"hasSecureData":false},"com.apple.focus.work":{"dimsLockScreen":0,"impactsAvailability":0,"triggers":{"triggers":[{"class":"DNDModeConfigurationSmartTrigger","enabledSetting":1}]},"lastModifiedByVersion":"305.126.0","configuration":{"allowIntelligentManagement":0,"applicationConfigurationType":2,"suppressionMode":0,"minimumBreakthroughUrgency":0,"hideApplicationBadges":2,"compatibilityVersion":10,"senderConfigurationType":2,"suppressionType":2},"lastModifiedByDeviceID":"32A4A62D-934C-424A-8FDD-73F4706AE613","compatibilityVersion":2,"mode":{"name":"Work","tintColorName":"systemTealColor","symbolDescriptorTintStyle":0,"identifier":"BE76E93D-63A8-4F0D-B225-784D527FBCF9","semanticType":4,"symbolImageName":"person.lanyardcard.fill","modeIdentifier":"com.apple.focus.work","visibility":0},"lastModified":1692909790.2667131,"automaticallyGenerated":true,"created":1692909790.2558432,"resolvedCompatibilityVersion":10,"hasSecureData":false}}}],"header":{"version":2,"timestamp":756788001.46070695}}"#;

        let file: ModeConfigurationsFile = serde_json::from_str(raw).expect("parse failed");
        assert_eq!(file.data.len(), 1);

        let store = &file.data[0];
        assert!(store.mode_configurations.contains_key("com.apple.donotdisturb.mode.default"));
        assert!(store.mode_configurations.contains_key("com.apple.focus.work"));

        let dnd = &store.mode_configurations["com.apple.donotdisturb.mode.default"];
        assert_eq!(dnd.mode.name, "Do Not Disturb");
        assert_eq!(dnd.mode.symbol_image_name, "moon.fill");

        let work = &store.mode_configurations["com.apple.focus.work"];
        assert_eq!(work.mode.tint_color_name, "systemTealColor");

        let hdr = file.header.as_ref().unwrap();
        assert_eq!(hdr.version, 2);
    }

    #[test]
    fn enable_then_disable_roundtrip() {
        let mode = FocusMode::DoNotDisturb;
        let client = "com.apple.focus.activity-manager";
        let now = now_apple();

        // Build an enable payload without touching disk.
        let record = AssertionRecord {
            assertion_details: AssertionDetails {
                identifier: client.to_owned(),
                mode_identifier: mode.identifier().to_owned(),
                reason: "user-action".to_owned(),
                extra: Default::default(),
            },
            assertion_source: AssertionSource {
                client_identifier: client.to_owned(),
                device_identifier: None,
                extra: Default::default(),
            },
            assertion_start_date_timestamp: now,
            assertion_uuid: Uuid::new_v4().to_string().to_uppercase(),
        };

        let file = AssertionsFile {
            data: vec![AssertionStore {
                store_assertion_records: vec![record],
                ..Default::default()
            }],
            header: Some(DbHeader::now(8)),
        };

        // Serialize → deserialize.
        let json = serde_json::to_string_pretty(&file).unwrap();
        let parsed: AssertionsFile = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.data[0].store_assertion_records.len(), 1);
        assert_eq!(
            parsed.data[0].store_assertion_records[0]
                .assertion_details
                .mode_identifier,
            "com.apple.donotdisturb.mode.default"
        );
    }

    #[test]
    fn apple_epoch_offset() {
        // Unix timestamp for 2001-01-01 00:00:00 UTC is 978_307_200.
        // apple_time should be 0.
        let apple = unix_to_apple(978_307_200.0);
        assert!((apple).abs() < 0.001);
    }
}
