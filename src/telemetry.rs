use crate::history::{history_dir, load_settings};
use crate::models::{DebloatAction, DeviceInfo};
use crate::network::{APP_VERSION, init_tls};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::backtrace::Backtrace;
use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEFAULT_METRI_BASE_URL: &str = "https://metri.reatoz.com";
const MAX_QUEUED_EVENTS: usize = 50;
const SEND_TIMEOUT_SECS: u64 = 5;
const PANIC_SEND_TIMEOUT_SECS: u64 = 2;

static QUEUE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static HOST_OS_VERSION_CACHE: OnceLock<String> = OnceLock::new();
static EVENT_SEQ: AtomicU64 = AtomicU64::new(1);

fn queue_lock() -> &'static Mutex<()> {
    QUEUE_LOCK.get_or_init(|| Mutex::new(()))
}

/// Returns the configured Metri base URL (default: `https://metri.reatoz.com`).
/// Runtime `COLKEAPP_METRI_URL` overrides compile-time `COLKEAPP_METRI_URL`.
pub fn resolve_base_url() -> String {
    if let Ok(v) = std::env::var("COLKEAPP_METRI_URL") {
        let trimmed = v.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    if let Some(v) = option_env!("COLKEAPP_METRI_URL") {
        let trimmed = v.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    DEFAULT_METRI_BASE_URL.to_string()
}

/// Returns the write-only Metri ingest key (`mtk_...`), if configured.
/// Priority: runtime `COLKEAPP_METRI_KEY` > compile-time `COLKEAPP_METRI_KEY`.
pub fn resolve_ingest_key() -> Option<String> {
    if let Ok(v) = std::env::var("COLKEAPP_METRI_KEY") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(v) = option_env!("COLKEAPP_METRI_KEY") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    None
}

pub fn is_configured() -> bool {
    resolve_ingest_key().is_some()
}

pub fn ingest_url() -> String {
    format!("{}/api/v1/ingest", resolve_base_url())
}

pub fn batch_ingest_url() -> String {
    format!("{}/api/v1/ingest/batch", resolve_base_url())
}

pub fn app_build_tag() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Returns the distribution channel tag (`github` or `appx`) for unified Metri analytics
/// across macOS, Windows, and Linux builds.
pub fn distribution_channel() -> String {
    if let Ok(v) = std::env::var("COLKEAPP_DIST_CHANNEL") {
        let clean = v.trim().to_lowercase();
        if !clean.is_empty() {
            return clip_chars(&clean, 24);
        }
    }
    if let Some(v) = option_env!("COLKEAPP_DIST_CHANNEL") {
        let clean = v.trim().to_lowercase();
        if !clean.is_empty() {
            return clip_chars(&clean, 24);
        }
    }
    "github".to_string()
}

/// Generates an opaque, anonymous hex identifier (e.g. `inst_...` or `evt_...`)
/// using OS random seed state + wall clock + process ID + monotonic counter.
pub fn generate_anon_id(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u64;
    let seq = EVENT_SEQ.fetch_add(1, Ordering::Relaxed);

    let mut h1 = RandomState::new().build_hasher();
    h1.write_u128(nanos);
    h1.write_u64(pid);
    h1.write_u64(seq);
    let a = h1.finish();

    let mut h2 = RandomState::new().build_hasher();
    h2.write_u64(a.rotate_left(17));
    h2.write_u64(seq.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let b = h2.finish();

    format!("{prefix}_{a:016x}{:08x}", (b & 0xFFFF_FFFF) as u32)
}

/// Ensures an anonymous `install_id` exists in `AppSettings`.
pub fn ensure_install_id(current: &str) -> (String, bool) {
    let trimmed = current.trim();
    if trimmed.len() >= 12 && trimmed.starts_with("inst_") {
        return (trimmed.to_string(), false);
    }
    (generate_anon_id("inst"), true)
}

/// Lightweight, once-cached host OS version string for diagnostic context.
pub fn host_os_version() -> &'static str {
    HOST_OS_VERSION_CACHE
        .get_or_init(detect_host_os_version)
        .as_str()
}

fn detect_host_os_version() -> String {
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            && out.status.success()
        {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() {
                return clip_chars(&s, 64);
            }
        }
        "macOS".into()
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(text) = fs::read_to_string("/etc/os-release") {
            for line in text.lines() {
                if let Some(val) = line.strip_prefix("PRETTY_NAME=") {
                    let clean = val.trim().trim_matches('"');
                    if !clean.is_empty() {
                        return clip_chars(clean, 64);
                    }
                }
            }
        }
        "Linux".into()
    }
    #[cfg(target_os = "windows")]
    {
        "Windows".into()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        std::env::consts::OS.into()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostTelemetrySnapshot {
    pub os: String,
    pub os_version: String,
    pub arch: String,
    pub locale: String,
}

impl HostTelemetrySnapshot {
    pub fn current(locale: &str) -> Self {
        Self {
            os: std::env::consts::OS.to_string(),
            os_version: host_os_version().to_string(),
            arch: std::env::consts::ARCH.to_string(),
            locale: clip_chars(locale.trim(), 24),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceTelemetrySnapshot {
    #[serde(rename = "type")]
    pub device_type: String,
    pub brand: String,
    pub model: String,
    pub codename: String,
    pub os: String,
    pub os_version: String,
}

impl DeviceTelemetrySnapshot {
    /// Extracts strictly non-PII hardware/ROM metadata (never includes ADB serial).
    pub fn from_device_info(info: &DeviceInfo) -> Self {
        let os_version = if info.sdk_int > 0 {
            format!("Android {} (SDK {})", info.android_version, info.sdk_int)
        } else if !info.android_version.is_empty() {
            format!("Android {}", info.android_version)
        } else {
            String::new()
        };
        let device_type = match info.form_factor {
            crate::models::DeviceFormFactor::Phone => "android_phone",
            crate::models::DeviceFormFactor::Tablet => "android_tablet",
            crate::models::DeviceFormFactor::Stb => "android_stb",
            crate::models::DeviceFormFactor::CarHeadUnit => "car_head_unit",
        };
        Self {
            device_type: device_type.to_string(),
            brand: clip_chars(info.brand.trim(), 64),
            model: clip_chars(info.model.trim(), 96),
            codename: clip_chars(info.device_codename.trim(), 64),
            os: clip_chars(info.os_display.trim(), 80),
            os_version: clip_chars(&os_version, 80),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryEvent {
    pub event_uid: String,
    pub event_type: String,
    pub severity: String,
    pub category: String,
    pub app_version: String,
    pub app_build: String,
    pub install_id: String,
    pub host: HostTelemetrySnapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<DeviceTelemetrySnapshot>,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub error_code: String,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub message: String,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub stack_trace: String,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<Value>,
    pub occurred_at: String,
}

#[derive(Debug, Clone)]
pub struct TelemetryReportBuilder {
    pub event_type: &'static str,
    pub severity: &'static str,
    pub category: &'static str,
    pub error_code: String,
    pub title: String,
    pub message: String,
    pub stack_trace: String,
    pub device: Option<DeviceTelemetrySnapshot>,
    pub tags: Vec<String>,
    pub payload: Option<Value>,
}

impl TelemetryReportBuilder {
    pub fn build(
        self,
        install_id: &str,
        locale: &str,
        serials_to_redact: &[&str],
    ) -> TelemetryEvent {
        let clean_title = clip_chars(&sanitize_pii(&self.title, serials_to_redact), 240);
        let clean_msg = clip_chars(&sanitize_pii(&self.message, serials_to_redact), 8000);
        let clean_trace = clip_chars(&sanitize_pii(&self.stack_trace, serials_to_redact), 32000);
        let clean_payload = self
            .payload
            .map(|v| sanitize_json_value(v, serials_to_redact));

        let dist = distribution_channel();
        let mut merged_tags: Vec<String> = self
            .tags
            .into_iter()
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        if !merged_tags.iter().any(|t| t == &dist) {
            merged_tags.push(dist);
        }
        let os_tag = std::env::consts::OS.to_lowercase();
        if !merged_tags.iter().any(|t| t == &os_tag) {
            merged_tags.push(os_tag);
        }
        merged_tags.truncate(12);

        TelemetryEvent {
            event_uid: generate_anon_id("evt"),
            event_type: self.event_type.to_string(),
            severity: self.severity.to_string(),
            category: clip_chars(&self.category.to_lowercase(), 64),
            app_version: APP_VERSION.to_string(),
            app_build: app_build_tag(),
            install_id: clip_chars(install_id, 80),
            host: HostTelemetrySnapshot::current(locale),
            device: self.device,
            error_code: clip_chars(self.error_code.trim(), 80),
            title: clean_title,
            message: clean_msg,
            stack_trace: clean_trace,
            tags: merged_tags,
            payload: clean_payload,
            occurred_at: Utc::now().to_rfc3339(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct TelemetryIngestReceipt {
    pub event_id: i64,
    #[serde(default)]
    pub issue_id: i64,
    #[serde(default)]
    pub feedback_id: i64,
}

#[derive(Debug, Clone)]
pub enum TelemetrySendError {
    NotConfigured,
    Permanent { status: u16, message: String },
    Transient(String),
}

impl std::fmt::Display for TelemetrySendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotConfigured => write!(
                f,
                "Metri ingest key (COLKEAPP_METRI_KEY) belum dikonfigurasi pada build ini."
            ),
            Self::Permanent { status, message } => {
                write!(f, "Metri menolak request (HTTP {status}): {message}")
            }
            Self::Transient(msg) => write!(f, "Gagal menghubungi Metri: {msg}"),
        }
    }
}

/// Sends a single telemetry event synchronously with a short timeout.
pub fn send_event_sync(
    event: &TelemetryEvent,
    timeout_secs: u64,
) -> Result<TelemetryIngestReceipt, TelemetrySendError> {
    let key = resolve_ingest_key().ok_or(TelemetrySendError::NotConfigured)?;
    send_event_to_url(&ingest_url(), &key, event, timeout_secs)
}

fn send_event_to_url(
    url: &str,
    key: &str,
    event: &TelemetryEvent,
    timeout_secs: u64,
) -> Result<TelemetryIngestReceipt, TelemetrySendError> {
    init_tls();
    let json_body = serde_json::to_string(event).map_err(|e| TelemetrySendError::Permanent {
        status: 400,
        message: format!("serialize event failed: {e}"),
    })?;

    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .http_status_as_error(false)
        .build();
    let agent: ureq::Agent = config.into();

    let mut resp = agent
        .post(url)
        .header("Content-Type", "application/json")
        .header("X-Metri-Key", key)
        .header(
            "User-Agent",
            format!("ColkeApp/{APP_VERSION} ({})", app_build_tag()),
        )
        .send(json_body.as_bytes())
        .map_err(|e| TelemetrySendError::Transient(e.to_string()))?;

    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .unwrap_or_default();

    if (200..300).contains(&status) {
        let receipt = serde_json::from_str::<TelemetryIngestReceipt>(&text).unwrap_or(
            TelemetryIngestReceipt {
                event_id: 0,
                issue_id: 0,
                feedback_id: 0,
            },
        );
        Ok(receipt)
    } else if status == 429 || status >= 500 {
        Err(TelemetrySendError::Transient(format!(
            "HTTP {status}: {}",
            extract_error_message(&text)
        )))
    } else {
        Err(TelemetrySendError::Permanent {
            status,
            message: extract_error_message(&text),
        })
    }
}

fn send_batch_to_url(
    url: &str,
    key: &str,
    events: &[TelemetryEvent],
    timeout_secs: u64,
) -> Result<usize, TelemetrySendError> {
    if events.is_empty() {
        return Ok(0);
    }
    init_tls();
    let payload = json!({ "events": events });
    let json_body = serde_json::to_string(&payload).map_err(|e| TelemetrySendError::Permanent {
        status: 400,
        message: format!("serialize batch failed: {e}"),
    })?;

    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .http_status_as_error(false)
        .build();
    let agent: ureq::Agent = config.into();

    let mut resp = agent
        .post(url)
        .header("Content-Type", "application/json")
        .header("X-Metri-Key", key)
        .header(
            "User-Agent",
            format!("ColkeApp/{APP_VERSION} ({})", app_build_tag()),
        )
        .send(json_body.as_bytes())
        .map_err(|e| TelemetrySendError::Transient(e.to_string()))?;

    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(128 * 1024)
        .read_to_string()
        .unwrap_or_default();

    if (200..300).contains(&status) {
        let accepted = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v.get("accepted").and_then(|n| n.as_u64()))
            .map(|n| n as usize)
            .unwrap_or(events.len());
        Ok(accepted)
    } else if status == 429 || status >= 500 {
        Err(TelemetrySendError::Transient(format!(
            "HTTP {status}: {}",
            extract_error_message(&text)
        )))
    } else {
        Err(TelemetrySendError::Permanent {
            status,
            message: extract_error_message(&text),
        })
    }
}

fn extract_error_message(body: &str) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(body)
        && let Some(msg) = v
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(|m| m.as_str())
    {
        return msg.to_string();
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        "empty response".to_string()
    } else {
        clip_chars(trimmed, 160)
    }
}

// ============================================================================
// Offline Retry Queue (`telemetry_queue.json`)
// ============================================================================

pub fn queue_file_path() -> PathBuf {
    history_dir().join("telemetry_queue.json")
}

pub fn pending_queue_len() -> usize {
    let _g = queue_lock().lock().ok();
    load_queue_from(&queue_file_path()).len()
}

fn load_queue_from(path: &Path) -> Vec<TelemetryEvent> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

fn save_queue_to(path: &Path, items: &[TelemetryEvent]) {
    if items.is_empty() {
        let _ = fs::remove_file(path);
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(items) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }
}

fn enqueue_event_to(path: &Path, event: TelemetryEvent) {
    let mut items = load_queue_from(path);
    if items.iter().any(|e| e.event_uid == event.event_uid) {
        return;
    }
    items.push(event);
    if items.len() > MAX_QUEUED_EVENTS {
        let drop_n = items.len() - MAX_QUEUED_EVENTS;
        items.drain(0..drop_n);
    }
    save_queue_to(path, &items);
}

pub fn enqueue_offline(event: TelemetryEvent) {
    let _g = queue_lock().lock().ok();
    enqueue_event_to(&queue_file_path(), event);
}

/// Flushes queued offline events (e.g. previous crashes or offline errors) via `/api/v1/ingest/batch`.
pub fn flush_queue_sync() -> Result<usize, TelemetrySendError> {
    let key = resolve_ingest_key().ok_or(TelemetrySendError::NotConfigured)?;
    let path = queue_file_path();
    let batch: Vec<TelemetryEvent> = {
        let _g = queue_lock().lock().ok();
        load_queue_from(&path)
    };
    if batch.is_empty() {
        return Ok(0);
    }

    let chunk_len = batch.len().min(MAX_QUEUED_EVENTS);
    match send_batch_to_url(
        &batch_ingest_url(),
        &key,
        &batch[..chunk_len],
        SEND_TIMEOUT_SECS,
    ) {
        Ok(accepted) => {
            let _g = queue_lock().lock().ok();
            let mut current = load_queue_from(&path);
            let sent_uids: std::collections::HashSet<&str> = batch[..chunk_len]
                .iter()
                .map(|e| e.event_uid.as_str())
                .collect();
            current.retain(|e| !sent_uids.contains(e.event_uid.as_str()));
            save_queue_to(&path, &current);
            Ok(accepted)
        }
        Err(TelemetrySendError::Permanent { status, message }) => {
            // Do not keep invalid payloads forever if rejected with 400/422; keep if paused (403)
            if status == 400 || status == 422 {
                let _g = queue_lock().lock().ok();
                save_queue_to(&path, &[]);
            }
            Err(TelemetrySendError::Permanent { status, message })
        }
        Err(e) => Err(e),
    }
}

/// Fire-and-forget telemetry dispatch on a background thread.
/// Never blocks UI; persists to the offline retry queue on transient failures.
pub fn send_async(event: TelemetryEvent) {
    if !is_configured() {
        return;
    }
    thread::spawn(move || {
        match send_event_sync(&event, SEND_TIMEOUT_SECS) {
            Ok(_) => {
                // Opportunistically drain any previously queued offline events.
                let _ = flush_queue_sync();
            }
            Err(TelemetrySendError::Transient(_)) => {
                enqueue_offline(event);
            }
            Err(TelemetrySendError::Permanent { .. } | TelemetrySendError::NotConfigured) => {}
        }
    });
}

/// Flushes offline queue in a background thread (called on startup after launch).
pub fn flush_queue_async() {
    if !is_configured() {
        return;
    }
    thread::spawn(|| {
        let _ = flush_queue_sync();
    });
}

// ============================================================================
// Automatic Panic / Crash Handler
// ============================================================================

/// Installs a panic hook that captures unhandled Rust panics,
/// queues the crash report locally, and attempts a fast best-effort upload to Metri.
pub fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let settings = load_settings();
        if is_configured() {
            let (install_id, _) = ensure_install_id(&settings.telemetry_install_id);
            let loc = info
                .location()
                .map(|l| format!("{}:{}", l.file(), l.line()))
                .unwrap_or_else(|| "unknown".into());
            let panic_msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "Unhandled Rust panic".to_string()
            };
            let bt = Backtrace::force_capture().to_string();

            let event = TelemetryReportBuilder {
                event_type: "crash",
                severity: "critical",
                category: "runtime",
                error_code: "RUST_PANIC".into(),
                title: format!("Unhandled panic at {loc}"),
                message: panic_msg,
                stack_trace: format!("location: {loc}\n\n{bt}"),
                device: None,
                tags: vec!["crash".into(), "panic".into()],
                payload: Some(json!({ "location": sanitize_pii(&loc, &[]) })),
            }
            .build(&install_id, settings.language.code(), &[]);

            // Always persist first in case the process aborts before network completes
            enqueue_offline(event.clone());
            if send_event_sync(&event, PANIC_SEND_TIMEOUT_SECS).is_ok() {
                // Remove from queue if instant send succeeded
                let path = queue_file_path();
                if let Ok(_g) = queue_lock().lock() {
                    let mut items = load_queue_from(&path);
                    items.retain(|e| e.event_uid != event.event_uid);
                    save_queue_to(&path, &items);
                }
            }
        }
        prev(info);
    }));
}

// ============================================================================
// Deterministic Error Classification (for accurate Metri issue grouping)
// ============================================================================

/// Detects transient ADB USB/Wi-Fi cable disconnect errors (e.g. `adb.exe: device '<serial>' not found`,
/// `device offline`, `no devices/emulators found`, `error: closed`, `ADB exit code Some(255)`,
/// or `protocol fault`) without falsely matching package/file "not found" errors.
pub fn is_adb_disconnect_error(err: &str) -> bool {
    let lower = err.to_lowercase();
    (lower.contains("device") && lower.contains("not found"))
        || lower.contains("device offline")
        || lower.contains("no devices/emulators found")
        || lower.contains("protocol fault")
        || lower.contains("error: closed")
        || lower.contains("adb exit code some(255)")
        || lower.contains("-1073741510")
        || (lower.contains("transport") && lower.contains("closed"))
        || (lower.contains("adb") && lower.contains("closed"))
}

/// Detects ADB RSA unauthorized or in-progress authorization errors emitted when a phone
/// hasn't accepted/revoked the USB Debugging RSA prompt or is still completing the RSA handshake
/// right after an ADB daemon restart (`adb.exe: device unauthorized` / `device still authorizing`).
pub fn is_adb_unauthorized_error(err: &str) -> bool {
    let lower = err.to_lowercase();
    lower.contains("device unauthorized")
        || lower.contains("device still authorizing")
        || lower.contains("still authorizing")
        || lower.contains("adb_vendor_keys")
        || (lower.contains("adb") && lower.contains("unauthorized"))
}

/// Detects transient host network drops (TCP reset / Windows os error 10054 / DNS / timeout)
/// during update downloads so they are recorded as diagnostic info rather than app bugs.
pub fn is_transient_network_error(err: &str) -> bool {
    let lower = err.to_lowercase();
    lower.contains("os error 10054")
        || lower.contains("forcibly closed")
        || lower.contains("connection reset")
        || lower.contains("connection aborted")
        || lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("broken pipe")
        || lower.contains("unexpected eof")
        || lower.contains("dns")
        || lower.contains("could not resolve")
}

/// Detects transient Android `package` binder service unavailability while a device is
/// still booting, locked after reboot, or recovering its ADB shell (`cmd: Can't find service: package`).
pub fn is_adb_service_unavailable_error(err: &str) -> bool {
    let lower = err.to_lowercase();
    lower.contains("can't find service: package")
        || lower.contains("cannot find service: package")
        || lower.contains("service package does not exist")
        || lower.contains("cmd: can't find service")
}

/// Classifies a package debloat/disable/restore failure into a stable
/// `(error_code, generic_title)` pair so Metri groups identical root causes cleanly.
pub fn classify_action_failure(
    action: DebloatAction,
    detail: &str,
) -> (&'static str, &'static str) {
    let lower = detail.to_lowercase();
    if lower.contains("delete_failed_internal_error") {
        return (
            "PM_DELETE_FAILED_INTERNAL",
            "pm uninstall --user 0 failed with DELETE_FAILED_INTERNAL_ERROR",
        );
    }
    if lower.contains("failure [-1000]") {
        return (
            "PM_UNINSTALL_PROTECTED_STUB",
            "pm uninstall --user 0 failed with Failure [-1000]",
        );
    }
    if lower.contains("package is non-disable")
        || lower.contains("package is protected")
        || lower.contains("non-disableable")
    {
        return (
            "PM_PACKAGE_NON_DISABLE",
            "Package is marked non-disable / OEM-protected by ROM",
        );
    }
    if lower.contains("only root can delete") || lower.contains("only root can") {
        return (
            "PM_ROOT_REQUIRED_SYSTEM_APP",
            "ROM blocks pm uninstall --user 0 for system apps without root",
        );
    }
    if lower.contains("delete_failed_device_policy_manager") || lower.contains("device owner") {
        return (
            "PM_BLOCKED_BY_MDM",
            "Package action blocked by Device Policy Manager / MDM",
        );
    }
    if lower.contains("not installed for 0") {
        return (
            "PM_NOT_INSTALLED_U0",
            "Package already not installed for user 0",
        );
    }
    if lower.contains("securityexception") || lower.contains("permission denial") {
        return (
            "PM_PERMISSION_DENIED",
            "Android PackageManager returned SecurityException / Permission Denial",
        );
    }
    if lower.contains("install_failed_user_restricted") {
        return (
            "PM_INSTALL_USER_RESTRICTED",
            "Restore blocked by INSTALL_FAILED_USER_RESTRICTED",
        );
    }
    if lower.contains("install_failed_update_incompatible") {
        return (
            "PM_INSTALL_INCOMPATIBLE",
            "APK restore failed with INSTALL_FAILED_UPDATE_INCOMPATIBLE",
        );
    }
    if lower.contains("unauthorized") {
        return (
            "ADB_UNAUTHORIZED",
            "Device reported ADB unauthorized during operation",
        );
    }
    if is_adb_disconnect_error(&lower) {
        return (
            "ADB_DEVICE_DISCONNECTED",
            "ADB device disconnected or went offline mid-operation",
        );
    }
    match action {
        DebloatAction::UninstallUser0 => (
            "PM_UNINSTALL_FAILED",
            "pm uninstall --user 0 returned failure",
        ),
        DebloatAction::Disable => (
            "PM_DISABLE_FAILED",
            "pm disable-user --user 0 returned failure",
        ),
        DebloatAction::RestoreExisting => (
            "PM_RESTORE_FAILED",
            "Package restore (install-existing / APK) failed",
        ),
        DebloatAction::Enable => ("PM_ENABLE_FAILED", "pm enable returned failure"),
    }
}

// ============================================================================
// Strict PII Scrubber (never leaks serials, usernames, LAN IPs, or emails)
// ============================================================================

pub fn sanitize_pii(input: &str, serials: &[&str]) -> String {
    let mut out = input.to_string();

    for s in serials {
        let trimmed = s.trim();
        if trimmed.len() >= 4 {
            out = out.replace(trimmed, "<redacted-serial>");
        }
    }

    // Scrub `-s <serial>` arguments in ADB command lines
    out = scrub_adb_serial_flag(&out);
    // Scrub user home directories (`/Users/<name>`, `/home/<name>`, `C:\Users\<name>`)
    out = scrub_path_segment(&out, "/Users/", '/');
    out = scrub_path_segment(&out, "/home/", '/');
    out = scrub_path_segment(&out, "C:\\Users\\", '\\');
    out = scrub_path_segment(&out, "c:\\Users\\", '\\');
    // Scrub email addresses
    out = scrub_emails(&out);
    // Scrub private IPv4 addresses (e.g. Wireless ADB LAN IPs)
    out = scrub_private_ipv4(&out);

    out
}

fn sanitize_json_value(val: Value, serials: &[&str]) -> Value {
    match val {
        Value::String(s) => Value::String(sanitize_pii(&s, serials)),
        Value::Array(arr) => Value::Array(
            arr.into_iter()
                .map(|v| sanitize_json_value(v, serials))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, sanitize_json_value(v, serials)))
                .collect(),
        ),
        other => other,
    }
}

fn scrub_adb_serial_flag(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if input[idx..].starts_with(" -s ") {
            out.push_str(" -s <redacted>");
            // Skip " -s "
            for _ in 0..3 {
                chars.next();
            }
            // Skip the serial token until whitespace or quote
            while let Some(&(_, c)) = chars.peek() {
                if c.is_whitespace() || c == '"' || c == '\'' || c == '\n' {
                    break;
                }
                chars.next();
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn scrub_path_segment(input: &str, prefix: &str, sep: char) -> String {
    let mut result = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(prefix) {
        result.push_str(&rest[..pos]);
        result.push_str(prefix);
        let after = &rest[pos + prefix.len()..];
        let end = after
            .find(|c: char| c == sep || c.is_whitespace() || c == '"' || c == '\'' || c == ')')
            .unwrap_or(after.len());
        if end > 0 {
            result.push_str("<user>");
            rest = &after[end..];
        } else {
            rest = after;
        }
    }
    result.push_str(rest);
    result
}

fn scrub_emails(input: &str) -> String {
    let tokens: Vec<String> = input
        .split(' ')
        .map(|tok| {
            let trimmed =
                tok.trim_matches(|c: char| matches!(c, ',' | '.' | ';' | ')' | '(' | '<' | '>'));
            if let Some((local, domain)) = trimmed.split_once('@')
                && !local.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && local
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
            {
                tok.replace(trimmed, "<redacted-email>")
            } else {
                tok.to_string()
            }
        })
        .collect();
    tokens.join(" ")
}

fn scrub_private_ipv4(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &input[i..];
        if (rest.starts_with("192.168.") || rest.starts_with("10.") || rest.starts_with("172."))
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
        {
            let mut end = 0;
            for b in rest.bytes() {
                if b.is_ascii_digit() || b == b'.' || b == b':' {
                    end += 1;
                } else {
                    break;
                }
            }
            let cand = &rest[..end];
            let host_part = cand.split(':').next().unwrap_or("");
            let octets: Vec<&str> = host_part.split('.').collect();
            if octets.len() == 4 && octets.iter().all(|o| o.parse::<u8>().is_ok()) {
                if cand.contains(':') {
                    out.push_str("<lan-ip>:<port>");
                } else {
                    out.push_str("<lan-ip>");
                }
                i += end;
                continue;
            }
        }
        if let Some(ch) = rest.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn clip_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let clipped: String = chars.by_ref().take(max_chars).collect();
    clipped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AdbConnectionState, CompatibilityStatus, OsFlavor};

    #[test]
    fn scrubs_serials_home_paths_emails_and_lan_ips() {
        let raw = "adb -s 597DYL7X5DYDTGNZ shell failed for /Users/agusiriawan/file.apk and C:\\Users\\Budi\\a.zip via 192.168.1.42:37891 contact user.test@example.com";
        let clean = sanitize_pii(raw, &["597DYL7X5DYDTGNZ"]);
        assert!(!clean.contains("597DYL7X5DYDTGNZ"));
        assert!(!clean.contains("agusiriawan"));
        assert!(!clean.contains("Budi"));
        assert!(!clean.contains("192.168.1.42"));
        assert!(!clean.contains("user.test@example.com"));
        assert!(clean.contains("/Users/<user>/file.apk"));
        assert!(clean.contains("C:\\Users\\<user>\\a.zip"));
        assert!(clean.contains("<lan-ip>:<port>"));
        assert!(clean.contains("<redacted-email>"));
    }

    #[test]
    fn builds_metri_compatible_json_without_serial() {
        let info = DeviceInfo {
            serial: "SECRET_SERIAL_999".into(),
            connection_state: AdbConnectionState::Device,
            manufacturer: "Xiaomi".into(),
            brand: "Xiaomi".into(),
            model: "Xiaomi 13T".into(),
            device_codename: "aristotle".into(),
            product_name: "aristotle_id".into(),
            android_version: "16".into(),
            sdk_int: 36,
            build_incremental: "OS3.0.301.0".into(),
            os_flavor: OsFlavor::HyperOS,
            os_display: "HyperOS 3".into(),
            form_factor: crate::models::DeviceFormFactor::Phone,
            screen_size: Some((1220, 2712)),
            bootloader_state: "locked".into(),
            users: vec![],
            storage: None,
            mdm_detected: false,
            can_restore_existing: true,
            compatibility: CompatibilityStatus::Supported,
            checks: vec![],
        };

        let ev = TelemetryReportBuilder {
            event_type: "error",
            severity: "error",
            category: "Debloat",
            error_code: "PM_DELETE_FAILED_INTERNAL".into(),
            title: "pm uninstall --user 0 failed with DELETE_FAILED_INTERNAL_ERROR".into(),
            message: "Failed on device SECRET_SERIAL_999 for com.miui.msa.global".into(),
            stack_trace: "adb -s SECRET_SERIAL_999 shell pm uninstall --user 0 com.miui.msa.global"
                .into(),
            device: Some(DeviceTelemetrySnapshot::from_device_info(&info)),
            tags: vec!["Xiaomi".into(), "HyperOS".into()],
            payload: Some(json!({ "package": "com.miui.msa.global" })),
        }
        .build("inst_0123456789abcdef01234567", "id", &[&info.serial]);

        let serialized = serde_json::to_string(&ev).unwrap();
        assert!(!serialized.contains("SECRET_SERIAL_999"));
        assert!(serialized.contains("\"event_type\":\"error\""));
        assert!(serialized.contains("\"category\":\"debloat\""));
        assert!(serialized.contains("\"codename\":\"aristotle\""));
        assert!(serialized.contains("\"os_version\":\"Android 16 (SDK 36)\""));
        assert!(ev.event_uid.starts_with("evt_"));
    }

    #[test]
    fn offline_queue_persists_deduplicates_and_caps_at_50() {
        let dir = std::env::temp_dir().join(format!(
            "colkeapp_telemetry_test_{}",
            generate_anon_id("tmp")
        ));
        let path = dir.join("telemetry_queue.json");
        for i in 0..55 {
            let mut ev = TelemetryReportBuilder {
                event_type: "error",
                severity: "error",
                category: "adb",
                error_code: "TEST_ERR".into(),
                title: format!("Test error {i}"),
                message: String::new(),
                stack_trace: String::new(),
                device: None,
                tags: vec![],
                payload: None,
            }
            .build("inst_test1234567890", "en", &[]);
            ev.event_uid = format!("evt_fixed_{i}");
            enqueue_event_to(&path, ev.clone());
            // Duplicate event_uid should be ignored
            enqueue_event_to(&path, ev);
        }

        let loaded = load_queue_from(&path);
        assert_eq!(loaded.len(), MAX_QUEUED_EVENTS);
        assert_eq!(loaded.first().unwrap().event_uid, "evt_fixed_5");
        assert_eq!(loaded.last().unwrap().event_uid, "evt_fixed_54");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn classifies_known_android_pm_errors_deterministically() {
        assert_eq!(
            classify_action_failure(
                DebloatAction::UninstallUser0,
                "Failure [DELETE_FAILED_INTERNAL_ERROR]"
            )
            .0,
            "PM_DELETE_FAILED_INTERNAL"
        );
        assert_eq!(
            classify_action_failure(
                DebloatAction::RestoreExisting,
                "Failure [INSTALL_FAILED_USER_RESTRICTED]"
            )
            .0,
            "PM_INSTALL_USER_RESTRICTED"
        );
        assert_eq!(
            classify_action_failure(
                DebloatAction::UninstallUser0,
                "Failure: package is non-disable"
            )
            .0,
            "PM_PACKAGE_NON_DISABLE"
        );
        assert_eq!(
            classify_action_failure(
                DebloatAction::UninstallUser0,
                "Failure [only root can delete system app for a particular user]"
            )
            .0,
            "PM_ROOT_REQUIRED_SYSTEM_APP"
        );
        assert_eq!(
            classify_action_failure(DebloatAction::Disable, "device unauthorized").0,
            "ADB_UNAUTHORIZED"
        );
        assert!(is_adb_disconnect_error(
            "adb.exe: device 'abc123' not found"
        ));
        assert!(is_adb_disconnect_error("error: device offline"));
        assert!(is_adb_disconnect_error("error: no devices/emulators found"));
        assert!(is_adb_disconnect_error("error: closed"));
        assert!(is_adb_disconnect_error("ADB exit code Some(255)"));
        assert!(is_adb_disconnect_error("ADB exit code Some(-1073741510)"));
        assert!(!is_adb_disconnect_error("Failure [not installed for 0]"));
        assert!(is_adb_unauthorized_error(
            "adb.exe: device unauthorized.\nThis adb server's $ADB_VENDOR_KEYS is not set"
        ));
        assert!(is_adb_unauthorized_error(
            "adb server version (40) doesn't match this client (41); killing...\r\n* daemon started successfully\r\nadb.exe: device still authorizing"
        ));
        assert!(is_adb_unauthorized_error(
            "* daemon not running; starting now at tcp:5037\r\n* daemon started successfully\r\nadb.exe: device still authorizing"
        ));
        assert!(!is_adb_unauthorized_error("Failure [-1000]"));
        assert!(is_transient_network_error(
            "Gagal mengunduh update dari GitHub: io: An existing connection was forcibly closed by the remote host. (os error 10054)"
        ));
        assert!(!is_transient_network_error(
            "Nama file installer tidak valid."
        ));
        assert!(!is_adb_disconnect_error(
            "java.lang.SecurityException: Shell does not have permission to access user 150"
        ));
        assert!(is_adb_service_unavailable_error(
            "cmd: Can't find service: package"
        ));
        assert!(is_adb_service_unavailable_error(
            "Error: service package does not exist"
        ));
        assert!(!is_adb_service_unavailable_error(
            "Failure [DELETE_FAILED_INTERNAL_ERROR]"
        ));
    }

    #[test]
    fn device_snapshot_emits_accurate_form_factor_types() {
        let mk = |ff: crate::models::DeviceFormFactor| {
            let info = DeviceInfo {
                serial: "SER".into(),
                connection_state: AdbConnectionState::Device,
                manufacturer: "Brand".into(),
                brand: "Brand".into(),
                model: "Model".into(),
                device_codename: "code".into(),
                product_name: "prod".into(),
                android_version: "14".into(),
                sdk_int: 34,
                build_incremental: "1".into(),
                os_flavor: OsFlavor::Other,
                os_display: "Android 14".into(),
                form_factor: ff,
                screen_size: None,
                bootloader_state: "locked".into(),
                users: vec![],
                storage: None,
                mdm_detected: false,
                can_restore_existing: true,
                compatibility: CompatibilityStatus::Supported,
                checks: vec![],
            };
            DeviceTelemetrySnapshot::from_device_info(&info).device_type
        };
        assert_eq!(mk(crate::models::DeviceFormFactor::Phone), "android_phone");
        assert_eq!(
            mk(crate::models::DeviceFormFactor::Tablet),
            "android_tablet"
        );
        assert_eq!(mk(crate::models::DeviceFormFactor::Stb), "android_stb");
        assert_eq!(
            mk(crate::models::DeviceFormFactor::CarHeadUnit),
            "car_head_unit"
        );
    }

    #[test]
    fn generates_distinct_anonymous_ids() {
        let a = generate_anon_id("inst");
        let b = generate_anon_id("inst");
        assert!(a.starts_with("inst_"));
        assert!(b.starts_with("inst_"));
        assert_ne!(a, b);
    }
}
