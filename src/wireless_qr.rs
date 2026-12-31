use crate::adb::AdbClient;
use qrcode::{Color, EcLevel, QrCode};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static QR_SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

/// Unambiguous ASCII alphabet (excludes `;`, `:`, `\`, `,` so the AOSP QR payload never needs escaping).
const ALPHABET: &[u8] = b"23456789abcdefghjkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ";

#[derive(Debug, Clone)]
pub struct QrPairingSession {
    pub session_id: u64,
    pub service_name: String,
    pub password: String,
    #[cfg_attr(not(test), allow(dead_code))]
    pub payload: String,
    pub width: usize,
    pub modules: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QrPairingPhase {
    WaitingForScan,
    Pairing { addr: String },
    Connecting { ip: String },
    Connected { msg: String },
    PairedNeedsPort { ip: String, msg: String },
    Failed(String),
}

impl QrPairingSession {
    /// Generates a fresh Android 11–16 Wireless Debugging QR Code session following the
    /// official AOSP payload spec: `WIFI:T:ADB;S:<service_name>;P:<password>;;`.
    pub fn generate() -> Result<Self, String> {
        let session_id = QR_SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
        let service_suffix = random_token(10, session_id ^ 0x51A7);
        let service_name = format!("studio-colke-{service_suffix}");
        let password = random_token(12, session_id ^ 0x9E37_79B9);
        Self::from_credentials(session_id, service_name, password)
    }

    pub fn from_credentials(
        session_id: u64,
        service_name: String,
        password: String,
    ) -> Result<Self, String> {
        let payload = format!("WIFI:T:ADB;S:{service_name};P:{password};;");
        let code = QrCode::with_error_correction_level(payload.as_bytes(), EcLevel::M)
            .map_err(|e| format!("Gagal membuat QR Code: {e}"))?;
        let width = code.width();
        let modules = code
            .into_colors()
            .into_iter()
            .map(|c| c == Color::Dark)
            .collect();
        Ok(Self {
            session_id,
            service_name,
            password,
            payload,
            width,
            modules,
        })
    }
}

fn random_token(len: usize, salt: u64) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u64;

    let mut out = String::with_capacity(len);
    for i in 0..len {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(nanos);
        h.write_u64(pid);
        h.write_u64(salt.wrapping_add((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)));
        let v = h.finish() as usize;
        out.push(ALPHABET[v % ALPHABET.len()] as char);
    }
    out
}

/// Extracts the host IP portion from an `ip:port` or `[ipv6]:port` address.
pub fn extract_host_ip(addr: &str) -> String {
    let trimmed = addr.trim();
    if let Some(rest) = trimmed.strip_prefix('[')
        && let Some((host, _)) = rest.split_once("]:")
    {
        return host.to_string();
    }
    if let Some((host, _)) = trimmed.rsplit_once(':') {
        return host.to_string();
    }
    trimmed.to_string()
}

/// Background watcher that polls `adb mdns services` for the phone's QR pairing broadcast
/// (`_adb-tls-pairing._tcp` matching `session.service_name`), pairs automatically, and then
/// discovers `_adb-tls-connect._tcp` on the same IP to connect without typing any port.
pub fn watch_qr_pairing<F>(
    adb: &AdbClient,
    session: &QrPairingSession,
    cancel: &Arc<AtomicBool>,
    mut on_phase: F,
) where
    F: FnMut(QrPairingPhase),
{
    on_phase(QrPairingPhase::WaitingForScan);

    // Ensure ADB server & mDNS discovery daemon are awake before polling.
    if let Err(err) = adb.check_mdns_available() {
        on_phase(QrPairingPhase::Failed(err));
        return;
    }

    let deadline = Instant::now() + Duration::from_secs(180);
    let wanted_lower = session.service_name.to_lowercase();

    while !cancel.load(Ordering::Relaxed) {
        if Instant::now() >= deadline {
            on_phase(QrPairingPhase::Failed(
                "Sesi QR kedaluwarsa (3 menit). Klik 'Buat QR Baru' untuk membuat kode baru."
                    .into(),
            ));
            return;
        }

        if let Ok(services) = adb.discover_mdns_services()
            && let Some(found) = services
                .into_iter()
                .find(|s| s.is_pairing && s.name.to_lowercase() == wanted_lower)
        {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            on_phase(QrPairingPhase::Pairing {
                addr: found.addr.clone(),
            });

            match adb.pair_wireless_qr(&found.addr, &session.password) {
                Ok(pair_msg) => {
                    let ip = extract_host_ip(&found.addr);
                    on_phase(QrPairingPhase::Connecting { ip: ip.clone() });
                    match adb.auto_connect_after_pair(&ip) {
                        Ok(conn_msg) => {
                            on_phase(QrPairingPhase::Connected {
                                msg: format!("{pair_msg} -> {conn_msg}"),
                            });
                        }
                        Err(hint_msg) => {
                            on_phase(QrPairingPhase::PairedNeedsPort {
                                ip,
                                msg: format!("{pair_msg}. {hint_msg}"),
                            });
                        }
                    }
                }
                Err(err) => {
                    on_phase(QrPairingPhase::Failed(format!(
                        "QR terdeteksi ({}) tetapi pairing gagal: {err}",
                        found.addr
                    )));
                }
            }
            return;
        }

        // Sleep in small slices so closing the modal cancels cleanly within ~100ms.
        for _ in 0..6 {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Paints a crisp, high-contrast QR Code (pure dark modules on pure white quiet-zone canvas)
/// suitable for instant scanning by Android 11–16 Wireless Debugging cameras in Light or Dark mode.
pub fn paint_qr_code(ui: &mut egui::Ui, session: &QrPairingSession, target_px: f32) {
    let quiet_modules = 3usize;
    let total_modules = session.width + quiet_modules * 2;
    let cell = (target_px / total_modules as f32).floor().max(2.0);
    let side = cell * total_modules as f32;

    let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
    let painter = ui.painter();

    // Pure white quiet-zone background + subtle frame border so scanners detect corners instantly.
    painter.rect_filled(rect, egui::CornerRadius::same(10), egui::Color32::WHITE);
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(10),
        egui::Stroke::new(1.0, egui::Color32::from_rgb(200, 212, 204)),
        egui::StrokeKind::Inside,
    );

    let dark = egui::Color32::from_rgb(12, 16, 15);
    let origin = rect.min;
    for y in 0..session.width {
        for x in 0..session.width {
            if session.modules[y * session.width + x] {
                let x0 = origin.x + ((x + quiet_modules) as f32) * cell;
                let y0 = origin.y + ((y + quiet_modules) as f32) * cell;
                let mod_rect =
                    egui::Rect::from_min_size(egui::pos2(x0, y0), egui::vec2(cell, cell));
                painter.rect_filled(mod_rect, egui::CornerRadius::ZERO, dark);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_aosp_adb_qr_payload_and_square_matrix() {
        let s1 = QrPairingSession::generate().unwrap();
        let s2 = QrPairingSession::generate().unwrap();

        assert!(s1.payload.starts_with("WIFI:T:ADB;S:studio-colke-"));
        assert!(s1.payload.contains(";P:"));
        assert!(s1.payload.ends_with(";;"));
        assert_eq!(s1.modules.len(), s1.width * s1.width);
        assert!(s1.width >= 25);
        assert_ne!(s1.service_name, s2.service_name);
        assert_ne!(s1.password, s2.password);
        // No reserved QR field delimiters inside service_name or password
        for ch in [';', ':', '\\', ','] {
            assert!(!s1.service_name.contains(ch));
            assert!(!s1.password.contains(ch));
        }
    }

    #[test]
    fn extracts_ipv4_and_ipv6_hosts_cleanly() {
        assert_eq!(extract_host_ip("192.168.1.42:37891"), "192.168.1.42");
        assert_eq!(extract_host_ip("[fe80::1]:41234"), "fe80::1");
        assert_eq!(extract_host_ip("10.0.0.5"), "10.0.0.5");
    }
}
