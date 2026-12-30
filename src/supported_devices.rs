use crate::history::supported_devices_cache_path;
use crate::i18n::{Language, tr};
use crate::models::DeviceFormFactor;
use crate::network::{APP_VERSION, init_tls};
use crate::telemetry::{resolve_base_url, resolve_ingest_key};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceClassFilter {
    All,
    Phone,
    Tablet,
    Stb,
    CarHeadUnit,
}

impl DeviceClassFilter {
    pub const ALL: &'static [Self] = &[
        Self::All,
        Self::Phone,
        Self::Tablet,
        Self::Stb,
        Self::CarHeadUnit,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Phone => "phone",
            Self::Tablet => "tablet",
            Self::Stb => "stb",
            Self::CarHeadUnit => "car_hu",
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::All => tr(lang, "Semua", "All"),
            Self::Phone => tr(lang, "HP Android", "Smartphones"),
            Self::Tablet => "Tablet",
            Self::Stb => "STB / TV",
            Self::CarHeadUnit => "Car Head Unit",
        }
    }

    pub fn matches_code(self, code: &str) -> bool {
        match self {
            Self::All => true,
            _ => self.code() == code,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifiedActivityFilter {
    All,
    Debloat,
    Tools,
    Flash,
}

impl VerifiedActivityFilter {
    pub const ALL: &'static [Self] = &[Self::All, Self::Debloat, Self::Tools, Self::Flash];

    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::All => tr(lang, "Semua Aktivitas", "All Activities"),
            Self::Debloat => tr(lang, "Teruji Debloat", "Debloat Verified"),
            Self::Tools => tr(lang, "Teruji Tools", "Tools Verified"),
            Self::Flash => tr(lang, "Teruji Flash", "Flash Verified"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupportedDeviceItem {
    pub brand: String,
    pub model: String,
    #[serde(default)]
    pub codename: String,
    #[serde(default = "default_device_class")]
    pub device_class: String,
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub os_version: String,
    #[serde(default = "default_support_tier")]
    pub support_tier: String,
    #[serde(default)]
    pub debloat: bool,
    #[serde(default)]
    pub debloat_runs: usize,
    #[serde(default)]
    pub tools: bool,
    #[serde(default)]
    pub tools_runs: usize,
    #[serde(default)]
    pub flash: bool,
    #[serde(default)]
    pub flash_runs: usize,
    #[serde(default)]
    pub scan_supported_runs: usize,
    #[serde(default)]
    pub total_events: usize,
    #[serde(default)]
    pub unique_installs: usize,
    #[serde(default)]
    pub from_live_metri: bool,
}

fn default_device_class() -> String {
    "phone".to_string()
}

fn default_support_tier() -> String {
    "verified".to_string()
}

impl SupportedDeviceItem {
    pub fn form_factor(&self) -> DeviceFormFactor {
        match self.device_class.as_str() {
            "tablet" => DeviceFormFactor::Tablet,
            "stb" => DeviceFormFactor::Stb,
            "car_hu" => DeviceFormFactor::CarHeadUnit,
            _ => DeviceFormFactor::Phone,
        }
    }

    pub fn class_short_label(&self, lang: Language) -> &'static str {
        self.form_factor().short_label(lang)
    }

    pub fn is_verified(&self) -> bool {
        self.debloat || self.tools || self.flash
    }

    pub fn matches_activity(&self, act: VerifiedActivityFilter) -> bool {
        match act {
            VerifiedActivityFilter::All => true,
            VerifiedActivityFilter::Debloat => self.debloat,
            VerifiedActivityFilter::Tools => self.tools,
            VerifiedActivityFilter::Flash => self.flash,
        }
    }

    pub fn matches_query(&self, q_lower: &str) -> bool {
        if q_lower.is_empty() {
            return true;
        }
        self.brand.to_lowercase().contains(q_lower)
            || self.model.to_lowercase().contains(q_lower)
            || self.codename.to_lowercase().contains(q_lower)
            || self.os.to_lowercase().contains(q_lower)
            || self.os_version.to_lowercase().contains(q_lower)
            || self.device_class.contains(q_lower)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupportedBrandGroup {
    pub brand: String,
    pub total_models: usize,
    pub verified_models: usize,
    pub debloat_models: usize,
    pub tools_models: usize,
    pub flash_models: usize,
    pub phone_count: usize,
    pub tablet_count: usize,
    pub stb_count: usize,
    pub car_hu_count: usize,
    pub devices: Vec<SupportedDeviceItem>,
}

#[derive(Debug, Clone, Default)]
pub struct SupportedCatalogSummary {
    pub total_models: usize,
    pub live_models: usize,
    pub total_brands: usize,
    pub debloat_models: usize,
    pub tools_models: usize,
    pub flash_models: usize,
    pub debloat_runs: usize,
    pub tools_runs: usize,
    pub flash_runs: usize,
    pub phone_count: usize,
    pub tablet_count: usize,
    pub stb_count: usize,
    pub car_hu_count: usize,
}

#[derive(Debug, Clone)]
pub struct SupportedDevicesCatalog {
    pub is_live: bool,
    pub from_cache: bool,
    pub synced_at: String,
    pub brands: Vec<SupportedBrandGroup>,
    pub summary: SupportedCatalogSummary,
}

impl SupportedDevicesCatalog {
    pub fn class_count(&self, filter: DeviceClassFilter) -> usize {
        match filter {
            DeviceClassFilter::All => self.summary.total_models,
            DeviceClassFilter::Phone => self.summary.phone_count,
            DeviceClassFilter::Tablet => self.summary.tablet_count,
            DeviceClassFilter::Stb => self.summary.stb_count,
            DeviceClassFilter::CarHeadUnit => self.summary.car_hu_count,
        }
    }
}

#[derive(Debug, Deserialize)]
struct MetriSupportedDevicesApi {
    #[serde(default)]
    generated_at: String,
    #[serde(default)]
    brands: Vec<MetriBrandWire>,
}

#[derive(Debug, Deserialize)]
struct MetriBrandWire {
    #[serde(default)]
    devices: Vec<SupportedDeviceItem>,
}

/// Loads cached live Metri catalog (if available) merged with the curated baseline
/// so the Supported Devices tab renders instantly with zero startup blocking.
pub fn load_initial_catalog() -> SupportedDevicesCatalog {
    let cache_path = supported_devices_cache_path();
    if let Ok(raw) = fs::read_to_string(&cache_path)
        && let Ok(mut cat) = parse_metri_supported_devices_json(&raw)
    {
        cat.is_live = false;
        cat.from_cache = true;
        return cat;
    }
    build_catalog(Vec::new(), false, false, String::new())
}

/// Fetches the live verified device catalog from Metri
/// (`GET {METRI_URL}/api/v1/android/supported-devices?app=colkeapp`),
/// persists a local offline cache, and merges with curated baseline entries.
pub fn fetch_metri_supported_devices() -> Result<SupportedDevicesCatalog, String> {
    init_tls();
    let key = resolve_ingest_key().ok_or_else(|| {
        "Kunci Metri (COLKEAPP_METRI_KEY) belum dikonfigurasi pada build ini.".to_string()
    })?;
    let base = resolve_base_url();
    let url = format!(
        "{}/api/v1/android/supported-devices?app=colkeapp",
        base.trim_end_matches('/')
    );

    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .build();
    let agent: ureq::Agent = config.into();

    let mut resp = agent
        .get(&url)
        .header("X-Metri-Key", &key)
        .header("User-Agent", format!("ColkeApp/{APP_VERSION}"))
        .call()
        .map_err(|e| format!("Gagal menghubungi Metri ({url}): {e}"))?;

    let status = resp.status().as_u16();
    let body = resp
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("Gagal membaca respons Metri: {e}"))?;

    if !(200..300).contains(&status) {
        return Err(format!("Metri mengembalikan HTTP {status}"));
    }

    let catalog = parse_metri_supported_devices_json(&body)?;

    // Save offline cache best-effort.
    let cache_path = supported_devices_cache_path();
    if let Some(parent) = cache_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = cache_path.with_extension("json.tmp");
    if fs::write(&tmp, &body).is_ok() {
        let _ = fs::rename(&tmp, &cache_path);
    }

    Ok(catalog)
}

pub fn parse_metri_supported_devices_json(raw: &str) -> Result<SupportedDevicesCatalog, String> {
    let wire: MetriSupportedDevicesApi = serde_json::from_str(raw)
        .map_err(|e| format!("Format JSON supported-devices tidak valid: {e}"))?;

    let mut live_items = Vec::new();
    for brand in wire.brands {
        for mut dev in brand.devices {
            if dev.model.trim().is_empty() {
                continue;
            }
            dev.from_live_metri = true;
            live_items.push(dev);
        }
    }

    let synced_at = wire
        .generated_at
        .split('T')
        .next()
        .unwrap_or("")
        .to_string();
    Ok(build_catalog(live_items, true, false, synced_at))
}

/// Merges live Metri telemetry entries on top of the curated multi-form-factor baseline
/// (HP Android, Tablet, STB / Android TV, Car Head Unit) and groups by brand.
fn build_catalog(
    live_items: Vec<SupportedDeviceItem>,
    is_live: bool,
    from_cache: bool,
    synced_at: String,
) -> SupportedDevicesCatalog {
    let mut by_key: HashMap<String, SupportedDeviceItem> = HashMap::new();

    // 1. Seed curated baseline first so Phone, Tablet, STB, and Car HU are always represented.
    for item in curated_baseline_devices() {
        let key = device_merge_key(&item.brand, &item.model);
        by_key.insert(key, item);
    }

    // 2. Overlay live Metri verified entries (live runs & OS details win and enrich baseline).
    for live in live_items {
        let key = device_merge_key(&live.brand, &live.model);
        if let Some(existing) = by_key.get_mut(&key) {
            existing.from_live_metri = true;
            existing.debloat |= live.debloat;
            existing.tools |= live.tools;
            existing.flash |= live.flash;
            existing.debloat_runs = existing.debloat_runs.max(live.debloat_runs);
            existing.tools_runs = existing.tools_runs.max(live.tools_runs);
            existing.flash_runs = existing.flash_runs.max(live.flash_runs);
            existing.scan_supported_runs =
                existing.scan_supported_runs.max(live.scan_supported_runs);
            existing.total_events = existing.total_events.max(live.total_events);
            existing.unique_installs = existing.unique_installs.max(live.unique_installs);
            if !live.codename.is_empty() {
                existing.codename = live.codename;
            }
            if !live.os.is_empty() {
                existing.os = live.os;
            }
            if !live.os_version.is_empty() {
                existing.os_version = live.os_version;
            }
            if existing.device_class == "phone" && live.device_class != "phone" {
                existing.device_class = live.device_class;
            }
            if existing.is_verified() {
                existing.support_tier = "verified".to_string();
            }
        } else {
            by_key.insert(key, live);
        }
    }

    // 3. Group by brand and compute summary counters.
    let mut grouped: BTreeMap<String, Vec<SupportedDeviceItem>> = BTreeMap::new();
    let mut summary = SupportedCatalogSummary::default();

    for item in by_key.into_values() {
        summary.total_models += 1;
        if item.from_live_metri {
            summary.live_models += 1;
        }
        if item.debloat {
            summary.debloat_models += 1;
            summary.debloat_runs += item.debloat_runs;
        }
        if item.tools {
            summary.tools_models += 1;
            summary.tools_runs += item.tools_runs;
        }
        if item.flash {
            summary.flash_models += 1;
            summary.flash_runs += item.flash_runs;
        }
        match item.device_class.as_str() {
            "tablet" => summary.tablet_count += 1,
            "stb" => summary.stb_count += 1,
            "car_hu" => summary.car_hu_count += 1,
            _ => summary.phone_count += 1,
        }
        grouped.entry(item.brand.clone()).or_default().push(item);
    }

    let mut brands = Vec::with_capacity(grouped.len());
    for (brand, mut devices) in grouped {
        devices.sort_by(|a, b| {
            let a_score = item_sort_score(a);
            let b_score = item_sort_score(b);
            b_score
                .cmp(&a_score)
                .then_with(|| b.total_events.cmp(&a.total_events))
                .then_with(|| a.model.to_lowercase().cmp(&b.model.to_lowercase()))
        });

        let mut grp = SupportedBrandGroup {
            brand,
            total_models: devices.len(),
            verified_models: 0,
            debloat_models: 0,
            tools_models: 0,
            flash_models: 0,
            phone_count: 0,
            tablet_count: 0,
            stb_count: 0,
            car_hu_count: 0,
            devices,
        };
        for d in &grp.devices {
            if d.is_verified() {
                grp.verified_models += 1;
            }
            if d.debloat {
                grp.debloat_models += 1;
            }
            if d.tools {
                grp.tools_models += 1;
            }
            if d.flash {
                grp.flash_models += 1;
            }
            match d.device_class.as_str() {
                "tablet" => grp.tablet_count += 1,
                "stb" => grp.stb_count += 1,
                "car_hu" => grp.car_hu_count += 1,
                _ => grp.phone_count += 1,
            }
        }
        brands.push(grp);
    }

    brands.sort_by(|a, b| {
        b.verified_models
            .cmp(&a.verified_models)
            .then_with(|| b.total_models.cmp(&a.total_models))
            .then_with(|| a.brand.to_lowercase().cmp(&b.brand.to_lowercase()))
    });
    summary.total_brands = brands.len();

    SupportedDevicesCatalog {
        is_live,
        from_cache,
        synced_at,
        brands,
        summary,
    }
}

fn device_merge_key(brand: &str, model: &str) -> String {
    format!(
        "{}|{}",
        brand.trim().to_lowercase(),
        model.trim().to_lowercase()
    )
}

fn item_sort_score(d: &SupportedDeviceItem) -> usize {
    let mut s = 0;
    if d.from_live_metri {
        s += 1000;
    }
    if d.flash {
        s += 300;
    }
    if d.debloat {
        s += 200;
    }
    if d.tools {
        s += 150;
    }
    s + d.debloat_runs + d.tools_runs + d.flash_runs
}

#[allow(clippy::too_many_arguments)]
fn base_dev(
    brand: &str,
    model: &str,
    codename: &str,
    device_class: &str,
    os: &str,
    os_version: &str,
    debloat: bool,
    tools: bool,
    flash: bool,
) -> SupportedDeviceItem {
    SupportedDeviceItem {
        brand: brand.to_string(),
        model: model.to_string(),
        codename: codename.to_string(),
        device_class: device_class.to_string(),
        os: os.to_string(),
        os_version: os_version.to_string(),
        support_tier: "verified".to_string(),
        debloat,
        debloat_runs: 0,
        tools,
        tools_runs: 0,
        flash,
        flash_runs: 0,
        scan_supported_runs: 0,
        total_events: 0,
        unique_installs: 0,
        from_live_metri: false,
    }
}

/// Curated baseline covering Smartphones, Tablets, STB / Android TV, and Car Head Units
/// verified during ColkeApp development & real-device testing. Enriched live from Metri.
fn curated_baseline_devices() -> Vec<SupportedDeviceItem> {
    vec![
        // Smartphones — Xiaomi / Redmi / POCO
        base_dev(
            "Xiaomi",
            "Xiaomi 13T",
            "aristotle",
            "phone",
            "HyperOS 2.0 / 3.0",
            "Android 15–16",
            true,
            true,
            false,
        ),
        base_dev(
            "Xiaomi",
            "Xiaomi 12T",
            "plato",
            "phone",
            "HyperOS 2.0",
            "Android 15",
            true,
            true,
            false,
        ),
        base_dev(
            "POCO",
            "POCO X6 Pro 5G",
            "duchamp",
            "phone",
            "HyperOS 2.0 / 3.0",
            "Android 15–16",
            true,
            true,
            false,
        ),
        base_dev(
            "POCO",
            "POCO M5",
            "rock",
            "phone",
            "HyperOS 1.0",
            "Android 14",
            true,
            true,
            false,
        ),
        base_dev(
            "POCO",
            "POCO M3 Pro 5G",
            "camellian",
            "phone",
            "MIUI 14",
            "Android 13",
            true,
            true,
            false,
        ),
        base_dev(
            "Redmi",
            "Redmi Note 13",
            "sapphire",
            "phone",
            "HyperOS 2.0",
            "Android 15",
            true,
            true,
            false,
        ),
        base_dev(
            "Redmi",
            "Redmi Note 8 Pro",
            "begonia",
            "phone",
            "MIUI 12",
            "Android 10",
            true,
            true,
            false,
        ),
        // Smartphones — Samsung, OPPO, Motorola, vivo, realme, Infinix, Google
        base_dev(
            "Samsung",
            "SM-A336E (Galaxy A33 5G)",
            "a33x",
            "phone",
            "Samsung One UI 8.0",
            "Android 16",
            true,
            true,
            false,
        ),
        base_dev(
            "Samsung",
            "SM-A127F (Galaxy A12)",
            "a12s",
            "phone",
            "Samsung One UI 5.1",
            "Android 13",
            true,
            true,
            false,
        ),
        base_dev(
            "OPPO",
            "CPH2387",
            "OP535DL1",
            "phone",
            "ColorOS 14",
            "Android 14",
            true,
            true,
            false,
        ),
        base_dev(
            "OPPO",
            "CPH2819",
            "",
            "phone",
            "ColorOS 17",
            "Android 17",
            true,
            true,
            false,
        ),
        base_dev(
            "OPPO",
            "CPH1909",
            "",
            "phone",
            "ColorOS 5.2",
            "Android 8.1",
            true,
            true,
            false,
        ),
        base_dev(
            "Motorola",
            "moto g45 5G",
            "fogos",
            "phone",
            "Motorola Hello UI",
            "Android 15",
            true,
            true,
            false,
        ),
        base_dev(
            "vivo",
            "vivo / iQOO Series",
            "",
            "phone",
            "Funtouch OS 13–15",
            "Android 13–15",
            true,
            true,
            false,
        ),
        base_dev(
            "realme",
            "realme UI Series",
            "",
            "phone",
            "realme UI 4–6",
            "Android 13–15",
            true,
            true,
            false,
        ),
        base_dev(
            "Infinix",
            "Infinix Note / Hot Series",
            "",
            "phone",
            "Transsion XOS 13–15",
            "Android 13–15",
            true,
            true,
            false,
        ),
        base_dev(
            "Google",
            "Pixel Series",
            "",
            "phone",
            "Stock Android",
            "Android 13–16",
            true,
            true,
            false,
        ),
        // Tablets
        base_dev(
            "Xiaomi",
            "Xiaomi Pad 6",
            "pipa",
            "tablet",
            "HyperOS 2.0",
            "Android 14–15",
            true,
            true,
            false,
        ),
        base_dev(
            "Redmi",
            "Redmi Pad SE",
            "xun",
            "tablet",
            "HyperOS 1.0 / 2.0",
            "Android 14",
            true,
            true,
            false,
        ),
        base_dev(
            "Samsung",
            "Galaxy Tab A9 / A9+",
            "gta9",
            "tablet",
            "Samsung One UI 6–7",
            "Android 14–15",
            true,
            true,
            false,
        ),
        base_dev(
            "OPPO",
            "OPPO Pad Air",
            "OPD2102",
            "tablet",
            "ColorOS for Pad",
            "Android 13–14",
            true,
            true,
            false,
        ),
        // STB / Android TV Boxes (Debloat + Tools + Armbian/OpenWrt Flash)
        base_dev(
            "FiberHome",
            "HG680-P (Amlogic S905X)",
            "p212",
            "stb",
            "Android TV / Armbian Linux",
            "Android 9–11 / Debian 12",
            true,
            true,
            true,
        ),
        base_dev(
            "FiberHome",
            "HG680-FJ (Amlogic S905X2)",
            "u214",
            "stb",
            "Android TV / Armbian Linux",
            "Android 9–11 / Debian 12",
            true,
            true,
            true,
        ),
        base_dev(
            "ZTE",
            "B860H v1 / v2.1 (S905X)",
            "p212",
            "stb",
            "Android TV / Armbian Linux",
            "Android 9 / Debian 12",
            true,
            true,
            true,
        ),
        base_dev(
            "ZTE",
            "B860H v5 (Amlogic S905X2)",
            "u214",
            "stb",
            "Android TV / Armbian Linux",
            "Android 9–11 / Debian 12",
            true,
            true,
            true,
        ),
        base_dev(
            "Xiaomi",
            "Mi Box S / TV Box S (2nd Gen)",
            "mdz",
            "stb",
            "Android TV / Google TV",
            "Android 9–12",
            true,
            true,
            false,
        ),
        // Car Head Units (Debloat + Tools + APK Sideload)
        base_dev(
            "Pioneer",
            "Pioneer Android 14 (9\"/10\" 8/128GB)",
            "carhu-pioneer",
            "car_hu",
            "Car Head Unit Android 14",
            "Android 14 (CarPlay & AA)",
            true,
            true,
            false,
        ),
        base_dev(
            "Orca",
            "Orca Eco / Pro Series",
            "ts10",
            "car_hu",
            "Car Head Unit Android",
            "Android 10–14",
            true,
            true,
            false,
        ),
        base_dev(
            "Sansui",
            "Sansui Android Head Unit",
            "ts18",
            "car_hu",
            "Car Head Unit Android",
            "Android 10–14",
            true,
            true,
            false,
        ),
        base_dev(
            "Nakamichi",
            "Nakamichi NAM Series",
            "uis7862",
            "car_hu",
            "Car Head Unit Android",
            "Android 10–13",
            true,
            true,
            false,
        ),
        base_dev(
            "Teyes",
            "Teyes CC3 / CC3 2K",
            "uis7862",
            "car_hu",
            "Car Head Unit Android",
            "Android 10–13",
            true,
            true,
            false,
        ),
        base_dev(
            "DHD",
            "DHD / FYT / TS10 / TS18 Generic HU",
            "fyt",
            "car_hu",
            "Car Head Unit Android",
            "Android 10–14",
            true,
            true,
            false,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_metri_supported_devices_and_merges_without_duplicates() {
        let json = r#"{
            "source": "metri",
            "app": "colkeapp",
            "generated_at": "2026-12-30T23:00:00Z",
            "brands": [
                {
                    "brand": "Xiaomi",
                    "devices": [
                        {
                            "brand": "Xiaomi",
                            "model": "Xiaomi 13T",
                            "codename": "aristotle",
                            "device_class": "phone",
                            "os": "HyperOS OS3.0",
                            "os_version": "Android 16 (SDK 36)",
                            "support_tier": "verified",
                            "debloat": true,
                            "debloat_runs": 14,
                            "tools": true,
                            "tools_runs": 19,
                            "flash": false,
                            "flash_runs": 0,
                            "total_events": 42,
                            "unique_installs": 7
                        },
                        {
                            "brand": "Xiaomi",
                            "model": "Xiaomi 14T Pro",
                            "codename": "rothko",
                            "device_class": "phone",
                            "os": "HyperOS 2.0",
                            "os_version": "Android 15 (SDK 35)",
                            "support_tier": "verified",
                            "debloat": true,
                            "debloat_runs": 3,
                            "tools": true,
                            "tools_runs": 5,
                            "flash": false,
                            "flash_runs": 0,
                            "total_events": 10,
                            "unique_installs": 2
                        }
                    ]
                }
            ]
        }"#;

        let cat = parse_metri_supported_devices_json(json).unwrap();
        assert!(cat.is_live);
        assert_eq!(cat.synced_at, "2026-12-30");
        assert!(cat.summary.phone_count > 0);
        assert!(cat.summary.tablet_count > 0);
        assert!(cat.summary.stb_count > 0);
        assert!(cat.summary.car_hu_count > 0);
        assert!(cat.summary.flash_models >= 4);

        let xiaomi = cat.brands.iter().find(|b| b.brand == "Xiaomi").unwrap();
        let x13t: Vec<_> = xiaomi
            .devices
            .iter()
            .filter(|d| d.model == "Xiaomi 13T")
            .collect();
        assert_eq!(x13t.len(), 1, "Xiaomi 13T should merge without duplicating");
        assert!(x13t[0].from_live_metri);
        assert_eq!(x13t[0].debloat_runs, 14);
        assert_eq!(x13t[0].tools_runs, 19);
        assert!(xiaomi.devices.iter().any(|d| d.model == "Xiaomi 14T Pro"));
    }
}
