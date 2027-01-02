use crate::adb::background_command;
use crate::stb_flasher::StbServerStack;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::net::{Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Connection parameters for an Armbian Linux STB on the local network.
#[derive(Debug, Clone)]
pub struct StbSshConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub key_path: String,
}

impl Default for StbSshConfig {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 22,
            username: "root".to_string(),
            password: String::new(),
            key_path: String::new(),
        }
    }
}

/// Discovered LAN host listening on TCP port 22.
#[derive(Debug, Clone)]
pub struct LanSshHost {
    pub ip: String,
    pub banner: String,
    pub latency_ms: u64,
    pub is_debian_ubuntu_hint: bool,
}

/// Live hardware, thermal, storage, eMMC, and Home Server readiness telemetry read over SSH.
#[derive(Debug, Clone)]
pub struct StbLiveTelemetry {
    pub hostname: String,
    pub os_pretty: String,
    pub kernel: String,
    pub arch: String,
    pub board_model: String,
    pub cpu_temp_c: Option<f32>,
    pub ram_total_mb: u64,
    pub ram_used_mb: u64,
    pub root_source: String,
    pub root_size: String,
    pub root_used_pct: String,
    pub booting_from_emmc: bool,
    pub emmc_device: Option<String>,
    pub emmc_size: Option<String>,
    pub ip_addr: String,
    pub uptime_human: String,
    pub docker_installed: bool,
    pub casaos_installed: bool,
    pub armbian_install_ready: bool,
}

impl StbLiveTelemetry {
    pub fn ram_usage_ratio(&self) -> f32 {
        if self.ram_total_mb == 0 {
            return 0.0;
        }
        (self.ram_used_mb as f32 / self.ram_total_mb as f32).clamp(0.0, 1.0)
    }

    pub fn boot_media_label(&self) -> &'static str {
        if self.booting_from_emmc {
            "Internal eMMC"
        } else if self.root_source.contains("mmcblk") {
            "MicroSD Card"
        } else if self.root_source.contains("sd") {
            "USB Flashdisk"
        } else {
            "External / Other"
        }
    }
}

/// Result of running an SSH provisioning task (CasaOS, Docker, apt update, eMMC install, etc.).
#[derive(Debug, Clone)]
pub struct StbSshTaskResult {
    pub action_title: String,
    pub success: bool,
    pub summary: String,
    pub dashboard_url: Option<String>,
}

/// Detects the machine's active LAN IPv4 `/24` prefix (e.g. `"192.168.1"`), without sending packets.
pub fn detect_local_subnet_prefix() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("1.1.1.1:80").ok()?;
    let local_ip = sock.local_addr().ok()?.ip();
    match local_ip {
        std::net::IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            Some(format!("{a}.{b}.{c}"))
        }
        _ => None,
    }
}

/// Fast parallel TCP port-22 LAN scanner that finds Armbian / Linux STB hosts on `<prefix>.1..254`.
pub fn scan_lan_ssh_hosts(subnet_prefix: &str) -> Result<Vec<LanSshHost>, String> {
    let prefix = subnet_prefix.trim().trim_end_matches('.');
    let octets: Vec<u8> = prefix
        .split('.')
        .filter_map(|p| p.parse::<u8>().ok())
        .collect();
    if octets.len() != 3 {
        return Err(format!(
            "Format prefix subnet harus 3 oktet IPv4 (contoh: 192.168.1), diterima: '{prefix}'"
        ));
    }

    let found: Arc<Mutex<Vec<LanSshHost>>> = Arc::new(Mutex::new(Vec::new()));
    let hosts: Vec<u8> = (1..=254).collect();

    // Scan in 4 waves of ~64 concurrent short-timeout sockets (finishes in ~1.2s total).
    for chunk in hosts.chunks(64) {
        let mut handles = Vec::with_capacity(chunk.len());
        for &last_octet in chunk {
            let a = octets[0];
            let b = octets[1];
            let c = octets[2];
            let found_ref = Arc::clone(&found);
            handles.push(thread::spawn(move || {
                let ip = Ipv4Addr::new(a, b, c, last_octet);
                let addr = SocketAddr::from((ip, 22));
                let t0 = Instant::now();
                if let Ok(mut stream) =
                    TcpStream::connect_timeout(&addr, Duration::from_millis(260))
                {
                    let latency_ms = t0.elapsed().as_millis() as u64;
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(320)));
                    let mut buf = [0u8; 160];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let banner = String::from_utf8_lossy(&buf[..n])
                        .lines()
                        .next()
                        .unwrap_or("SSH-2.0")
                        .trim()
                        .to_string();
                    let low = banner.to_lowercase();
                    let is_linux = low.contains("debian")
                        || low.contains("ubuntu")
                        || low.contains("armbian")
                        || low.contains("openssh");
                    if let Ok(mut guard) = found_ref.lock() {
                        guard.push(LanSshHost {
                            ip: ip.to_string(),
                            banner,
                            latency_ms,
                            is_debian_ubuntu_hint: is_linux,
                        });
                    }
                }
            }));
        }
        for h in handles {
            let _ = h.join();
        }
    }

    let mut list = found.lock().map(|g| g.clone()).unwrap_or_default();
    list.sort_by(|a, b| {
        b.is_debian_ubuntu_hint
            .cmp(&a.is_debian_ubuntu_hint)
            .then_with(|| a.ip.cmp(&b.ip))
    });
    Ok(list)
}

/// Temporary RAII guard that creates an executable askpass script for OpenSSH
/// (`SSH_ASKPASS_REQUIRE=force`) reading the password from an env var (never CLI argv!),
/// and deletes it immediately on drop.
struct AskPassGuard {
    path: PathBuf,
}

impl AskPassGuard {
    fn create() -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let pid = std::process::id();

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = std::env::temp_dir().join(format!("colkeapp_askpass_{pid}_{nanos}.sh"));
            fs::write(&path, "#!/bin/sh\nprintf '%s\\n' \"$COLKEAPP_SSH_PASS\"\n")
                .map_err(|e| format!("Gagal membuat helper askpass SSH: {e}"))?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700))
                .map_err(|e| format!("Gagal set permission askpass SSH: {e}"))?;
            Ok(Self { path })
        }
        #[cfg(windows)]
        {
            let path = std::env::temp_dir().join(format!("colkeapp_askpass_{pid}_{nanos}.cmd"));
            fs::write(&path, "@echo off\r\necho %COLKEAPP_SSH_PASS%\r\n")
                .map_err(|e| format!("Gagal membuat helper askpass SSH Windows: {e}"))?;
            Ok(Self { path })
        }
    }
}

impl Drop for AskPassGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn build_ssh_command(
    cfg: &StbSshConfig,
    remote_cmd: &str,
) -> Result<(Command, Option<AskPassGuard>), String> {
    let host = cfg.host.trim();
    if host.is_empty() {
        return Err("Alamat IP STB Armbian belum diisi.".to_string());
    }
    let user = if cfg.username.trim().is_empty() {
        "root"
    } else {
        cfg.username.trim()
    };
    let port = if cfg.port == 0 { 22 } else { cfg.port };

    let mut cmd = background_command("ssh");
    cmd.args([
        "-o",
        "StrictHostKeyChecking=accept-new",
        "-o",
        "ConnectTimeout=10",
        "-o",
        "ServerAliveInterval=15",
        "-o",
        "NumberOfPasswordPrompts=1",
        "-p",
        &port.to_string(),
    ]);

    let mut askpass_guard = None;
    if !cfg.key_path.trim().is_empty() {
        cmd.args(["-i", cfg.key_path.trim()]);
        cmd.args(["-o", "BatchMode=yes"]);
    } else if !cfg.password.is_empty() {
        let guard = AskPassGuard::create()?;
        cmd.env("SSH_ASKPASS", &guard.path);
        cmd.env("SSH_ASKPASS_REQUIRE", "force");
        cmd.env("DISPLAY", "colkeapp:0");
        cmd.env("COLKEAPP_SSH_PASS", &cfg.password);
        askpass_guard = Some(guard);
    } else {
        cmd.args(["-o", "BatchMode=yes"]);
    }

    cmd.arg(format!("{user}@{host}"));
    cmd.arg(remote_cmd);
    cmd.stdin(Stdio::null());
    Ok((cmd, askpass_guard))
}

/// Runs a short remote command over SSH and captures stdout + stderr.
pub fn run_ssh_command(cfg: &StbSshConfig, remote_cmd: &str) -> Result<String, String> {
    let (mut cmd, _guard) = build_ssh_command(cfg, remote_cmd)?;
    let out = cmd
        .output()
        .map_err(|e| format!("Gagal menjalankan klien SSH sistem: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        let detail = if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else if !stdout.trim().is_empty() {
            stdout.trim().to_string()
        } else {
            format!("SSH exit code {:?}", out.status.code())
        };
        Err(format!("SSH gagal ({}): {detail}", cfg.host.trim()))
    }
}

/// Runs a long-running remote provisioning command over SSH and streams stdout/stderr lines live.
pub fn stream_ssh_command<F>(
    cfg: &StbSshConfig,
    remote_cmd: &str,
    mut on_line: F,
) -> Result<i32, String>
where
    F: FnMut(String),
{
    let wrapped = format!("({remote_cmd}) 2>&1");
    let (mut cmd, _guard) = build_ssh_command(cfg, &wrapped)?;
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Gagal memulai proses SSH: {e}"))?;

    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            on_line(line);
        }
    }
    if let Some(stderr) = child.stderr.take() {
        let reader = BufReader::new(stderr);
        for line in reader.lines().map_while(Result::ok) {
            if !line.trim().is_empty() {
                on_line(format!("[stderr] {line}"));
            }
        }
    }

    let status = child
        .wait()
        .map_err(|e| format!("Gagal menunggu proses SSH selesai: {e}"))?;
    Ok(status.code().unwrap_or(-1))
}

/// Reads live Armbian STB hardware, thermal, RAM, root/eMMC storage, Docker & CasaOS status.
pub fn probe_armbian_stb_telemetry(cfg: &StbSshConfig) -> Result<StbLiveTelemetry, String> {
    let probe_script = r#"
echo "HOSTNAME=$(hostname 2>/dev/null)"
echo "OS_PRETTY=$(grep -m1 '^PRETTY_NAME=' /etc/os-release 2>/dev/null | cut -d= -f2- | tr -d '\"')"
echo "KERNEL=$(uname -r 2>/dev/null)"
echo "ARCH=$(uname -m 2>/dev/null)"
echo "BOARD_MODEL=$(tr -d '\0' < /proc/device-tree/model 2>/dev/null)"
echo "TEMP_RAW=$(cat /sys/class/thermal/thermal_zone0/temp 2>/dev/null)"
echo "RAM_LINE=$(free -m 2>/dev/null | awk '/^Mem:/ {print $2, $3}')"
echo "ROOT_SOURCE=$(findmnt -n -o SOURCE / 2>/dev/null)"
echo "ROOT_DF=$(df -h / 2>/dev/null | awk 'NR==2 {print $2, $5}')"
echo "EMMC_LINE=$(lsblk -d -n -o NAME,SIZE,TYPE 2>/dev/null | grep -E 'mmcblk[0-9]' | head -n 4 | tr '\n' ';')"
echo "IP_ADDR=$(hostname -I 2>/dev/null | awk '{print $1}')"
echo "UPTIME=$(uptime -p 2>/dev/null || uptime 2>/dev/null)"
echo "HAS_DOCKER=$(command -v docker >/dev/null 2>&1 && echo 1 || echo 0)"
echo "HAS_CASAOS=$(command -v casaos >/dev/null 2>&1 || systemctl is-active casaos >/dev/null 2>&1 && echo 1 || echo 0)"
echo "HAS_ARMBIAN_INSTALL=$(command -v armbian-install >/dev/null 2>&1 && echo 1 || echo 0)"
"#;
    let raw = run_ssh_command(cfg, probe_script)?;
    Ok(parse_stb_telemetry_output(&raw, cfg.host.trim()))
}

pub fn parse_stb_telemetry_output(raw: &str, fallback_ip: &str) -> StbLiveTelemetry {
    let mut kv = std::collections::HashMap::new();
    for line in raw.lines() {
        if let Some((k, v)) = line.split_once('=') {
            kv.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    let get = |k: &str| kv.get(k).cloned().unwrap_or_default();

    let cpu_temp_c = get("TEMP_RAW")
        .parse::<f32>()
        .ok()
        .map(|v| if v > 200.0 { v / 1000.0 } else { v });

    let mut ram_total_mb = 0u64;
    let mut ram_used_mb = 0u64;
    let ram_line = get("RAM_LINE");
    let ram_parts: Vec<&str> = ram_line.split_whitespace().collect();
    if ram_parts.len() >= 2 {
        ram_total_mb = ram_parts[0].parse().unwrap_or(0);
        ram_used_mb = ram_parts[1].parse().unwrap_or(0);
    }

    let root_source = get("ROOT_SOURCE");
    let root_df = get("ROOT_DF");
    let df_parts: Vec<&str> = root_df.split_whitespace().collect();
    let root_size = df_parts.first().copied().unwrap_or("-").to_string();
    let root_used_pct = df_parts.get(1).copied().unwrap_or("-").to_string();

    // Parse mmcblk list: on Amlogic S905X (HG680P / B860H), eMMC is usually mmcblk2 (or mmcblk1/0)
    // and shows alongside boot0/boot1 or larger internal storage.
    let mut emmc_device = None;
    let mut emmc_size = None;
    let mut mmc_disks: Vec<(String, String)> = Vec::new();
    for chunk in get("EMMC_LINE").split(';') {
        let f: Vec<&str> = chunk.split_whitespace().collect();
        if f.len() >= 2 && !f[0].contains("boot") && !f[0].contains("rpmb") {
            mmc_disks.push((f[0].to_string(), f[1].to_string()));
        }
    }
    // Prefer mmcblk2 (typical Amlogic eMMC), else any mmcblk not backing root, else the single mmcblk.
    if let Some((name, size)) = mmc_disks
        .iter()
        .find(|(n, _)| n == "mmcblk2")
        .or_else(|| mmc_disks.iter().find(|(n, _)| !root_source.contains(n)))
        .or_else(|| mmc_disks.first())
    {
        emmc_device = Some(format!("/dev/{name}"));
        emmc_size = Some(size.clone());
    }

    let booting_from_emmc = emmc_device
        .as_deref()
        .is_some_and(|e| root_source.starts_with(e))
        || root_source.contains("mmcblk2");

    let ip_addr = {
        let found = get("IP_ADDR");
        if found.is_empty() {
            fallback_ip.to_string()
        } else {
            found
        }
    };

    StbLiveTelemetry {
        hostname: {
            let h = get("HOSTNAME");
            if h.is_empty() {
                "armbian-stb".into()
            } else {
                h
            }
        },
        os_pretty: {
            let o = get("OS_PRETTY");
            if o.is_empty() {
                "Armbian Linux".into()
            } else {
                o
            }
        },
        kernel: get("KERNEL"),
        arch: get("ARCH"),
        board_model: get("BOARD_MODEL"),
        cpu_temp_c,
        ram_total_mb,
        ram_used_mb,
        root_source,
        root_size,
        root_used_pct,
        booting_from_emmc,
        emmc_device,
        emmc_size,
        ip_addr,
        uptime_human: get("UPTIME"),
        docker_installed: get("HAS_DOCKER") == "1",
        casaos_installed: get("HAS_CASAOS") == "1",
        armbian_install_ready: get("HAS_ARMBIAN_INSTALL") == "1",
    }
}

/// Installs one Home Server stack preset (e.g. CasaOS, Docker, Portainer, Dockge, AdGuard Home, Tailscale)
/// over SSH with live line-by-line log streaming.
pub fn install_stb_server_stack<F>(
    cfg: &StbSshConfig,
    stack: &StbServerStack,
    mut on_line: F,
) -> Result<StbSshTaskResult, String>
where
    F: FnMut(String),
{
    on_line(format!(
        "=== Memulai instalasi {} di {} ===",
        stack.name,
        cfg.host.trim()
    ));
    on_line(format!("$ {}", stack.install_cmd));

    // Ensure curl & sudo exist when running as root on minimal Armbian Server builds
    let prep = "export DEBIAN_FRONTEND=noninteractive; \
                if ! command -v curl >/dev/null 2>&1; then apt-get update && apt-get install -y curl ca-certificates; fi; \
                if ! command -v sudo >/dev/null 2>&1; then apt-get install -y sudo; fi";
    let full_cmd = format!("{prep} && {}", stack.install_cmd);

    let code = stream_ssh_command(cfg, &full_cmd, &mut on_line)?;
    let success = code == 0;
    let dash = stack.resolved_dashboard_url(cfg.host.trim());
    let summary = if success {
        if let Some(ref url) = dash {
            format!("{} berhasil terpasang! Buka dashboard di {url}", stack.name)
        } else {
            format!("{} berhasil terpasang di {}.", stack.name, cfg.host.trim())
        }
    } else {
        format!(
            "Instalasi {} selesai dengan kode error {code}. Periksa log terminal di atas.",
            stack.name
        )
    };
    Ok(StbSshTaskResult {
        action_title: format!("Install {}", stack.name),
        success,
        summary,
        dashboard_url: if success { dash } else { None },
    })
}

/// Runs `apt-get update && apt-get upgrade -y` on the Armbian STB with live streaming logs.
pub fn run_stb_system_update<F>(
    cfg: &StbSshConfig,
    mut on_line: F,
) -> Result<StbSshTaskResult, String>
where
    F: FnMut(String),
{
    on_line(format!(
        "=== Memperbarui paket Armbian di {} ===",
        cfg.host.trim()
    ));
    let cmd = "export DEBIAN_FRONTEND=noninteractive; apt-get update && apt-get upgrade -y";
    let code = stream_ssh_command(cfg, cmd, &mut on_line)?;
    let success = code == 0;
    Ok(StbSshTaskResult {
        action_title: "Armbian System Update".into(),
        success,
        summary: if success {
            "Sistem Armbian berhasil diperbarui (apt update & upgrade selesai).".into()
        } else {
            format!("Update Armbian berhenti dengan kode {code}.")
        },
        dashboard_url: None,
    })
}

/// Runs Ophub's `armbian-install` guided eMMC migration (non-interactive stdin feed for Board ID & ext4).
/// Recommended for HG680-P (ID `105`), B860H (`106`), B860H-V5 (`309`), HG680-FJ (`308`).
pub fn run_stb_emmc_install<F>(
    cfg: &StbSshConfig,
    board_id: &str,
    mut on_line: F,
) -> Result<StbSshTaskResult, String>
where
    F: FnMut(String),
{
    let id = board_id.trim();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!(
            "ID board `armbian-install` harus berupa angka valid (contoh: 105 untuk HG680-P), diterima: '{id}'"
        ));
    }
    on_line(format!(
        "=== Memulai migrasi Armbian ke eMMC internal (Board ID: {id}, Filesystem: ext4) ==="
    ));
    on_line(
        "PERINGATAN: Jangan cabut adaptor listrik STB selama proses copy ke eMMC berlangsung!"
            .to_string(),
    );

    // Feed Board ID + '1' (ext4) to ophub's armbian-install non-interactively
    let cmd = format!(
        "if ! command -v armbian-install >/dev/null 2>&1; then echo 'ERROR: armbian-install tidak ditemukan'; exit 127; fi; \
         printf '{id}\\n1\\n' | armbian-install -m yes -a no"
    );
    let code = stream_ssh_command(cfg, &cmd, &mut on_line)?;
    let success = code == 0;
    Ok(StbSshTaskResult {
        action_title: format!("Install ke eMMC (ID {id})"),
        success,
        summary: if success {
            "Migrasi ke eMMC selesai! Klik 'Poweroff STB', cabut MicroSD/USB, lalu nyalakan ulang STB untuk boot langsung dari eMMC internal."
                .into()
        } else {
            format!(
                "armbian-install keluar dengan kode {code}. Jika board butuh pilihan interaktif, gunakan tombol 'Buka SSH Terminal Interaktif'."
            )
        },
        dashboard_url: None,
    })
}

/// Safely powers off the Armbian STB (needed after `armbian-install` before unplugging SD card).
pub fn poweroff_stb(cfg: &StbSshConfig) -> Result<String, String> {
    let _ = run_ssh_command(cfg, "sync && (nohup poweroff >/dev/null 2>&1 &)");
    Ok(format!(
        "Perintah `poweroff` dikirim ke {}. Tunggu lampu LED STB mati (~10 detik), lalu cabut MicroSD/USB sebelum menyalakan ulang.",
        cfg.host.trim()
    ))
}

/// Opens the native OS terminal directly into an interactive SSH session to the STB
/// (ideal for first-login password setup or watching `armbian-install` interactively).
pub fn launch_interactive_ssh_terminal(
    cfg: &StbSshConfig,
    board_id_hint: Option<&str>,
) -> Result<String, String> {
    let host = cfg.host.trim();
    if host.is_empty() {
        return Err("Masukkan IP STB terlebih dahulu.".into());
    }
    let user = if cfg.username.trim().is_empty() {
        "root"
    } else {
        cfg.username.trim()
    };
    let port = if cfg.port == 0 { 22 } else { cfg.port };
    #[cfg_attr(target_os = "windows", allow(unused_variables))]
    let hint = board_id_hint
        .filter(|s| !s.trim().is_empty())
        .map(|id| format!("echo 'ColkeApp Hint: Jalankan armbian-install -> pilih ID {id} -> pilih 1 (ext4)'; "))
        .unwrap_or_default();
    #[cfg_attr(target_os = "windows", allow(unused_variables))]
    let ssh_cmd = format!("{hint}ssh -p {port} {user}@{host}");

    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "tell application \"Terminal\"\nactivate\ndo script \"{}\"\nend tell",
            ssh_cmd.replace('\\', "\\\\").replace('"', "\\\"")
        );
        let out = Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| format!("Gagal membuka Terminal.app macOS: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "osascript gagal membuka Terminal: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(format!("Terminal macOS dibuka untuk SSH {user}@{host}."))
    }
    #[cfg(target_os = "windows")]
    {
        let cmd_str = format!("ssh -p {port} {user}@{host}");
        let res = background_command("cmd")
            .args(["/C", "start", "cmd", "/K", &cmd_str])
            .spawn();
        match res {
            Ok(_) => Ok(format!("Terminal Windows dibuka untuk SSH {user}@{host}.")),
            Err(e) => Err(format!("Gagal membuka Command Prompt Windows: {e}")),
        }
    }
    #[cfg(target_os = "linux")]
    {
        let candidates: [(&str, Vec<String>); 3] = [
            (
                "x-terminal-emulator",
                vec!["-e".into(), format!("sh -c \"{ssh_cmd}; exec sh\"")],
            ),
            (
                "gnome-terminal",
                vec![
                    "--".into(),
                    "sh".into(),
                    "-c".into(),
                    format!("{ssh_cmd}; exec sh"),
                ],
            ),
            (
                "konsole",
                vec![
                    "-e".into(),
                    "sh".into(),
                    "-c".into(),
                    format!("{ssh_cmd}; exec sh"),
                ],
            ),
        ];
        for (bin, args) in candidates {
            if Command::new(bin).args(&args).spawn().is_ok() {
                return Ok(format!(
                    "Terminal Linux ({bin}) dibuka untuk SSH {user}@{host}."
                ));
            }
        }
        Err(format!(
            "Tidak menemukan terminal GUI Linux. Jalankan manual: ssh -p {port} {user}@{host}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_armbian_hg680p_ssh_telemetry() {
        let sample = "\
HOSTNAME=armbian-hg680p
OS_PRETTY=Debian GNU/Linux 12 (bookworm)
KERNEL=6.12.122-ophub
ARCH=aarch64
BOARD_MODEL=Amlogic Meson GXL (S905X) P212 Development Board
TEMP_RAW=48500
RAM_LINE=1920 412
ROOT_SOURCE=/dev/mmcblk1p2
ROOT_DF=29G 14%
EMMC_LINE=mmcblk1 29.7G disk;mmcblk2 7.3G disk;mmcblk2boot0 4M disk;
IP_ADDR=192.168.1.44
UPTIME=up 23 minutes
HAS_DOCKER=1
HAS_CASAOS=1
HAS_ARMBIAN_INSTALL=1
";
        let t = parse_stb_telemetry_output(sample, "192.168.1.44");
        assert_eq!(t.hostname, "armbian-hg680p");
        assert_eq!(t.os_pretty, "Debian GNU/Linux 12 (bookworm)");
        assert_eq!(t.cpu_temp_c, Some(48.5));
        assert_eq!(t.ram_total_mb, 1920);
        assert_eq!(t.ram_used_mb, 412);
        assert!(!t.booting_from_emmc);
        assert_eq!(t.boot_media_label(), "MicroSD Card");
        assert_eq!(t.emmc_device.as_deref(), Some("/dev/mmcblk2"));
        assert_eq!(t.emmc_size.as_deref(), Some("7.3G"));
        assert!(t.docker_installed);
        assert!(t.casaos_installed);
        assert!(t.armbian_install_ready);
    }

    #[test]
    fn detects_booting_from_internal_emmc() {
        let sample = "\
HOSTNAME=hg680p-server
ROOT_SOURCE=/dev/mmcblk2p2
EMMC_LINE=mmcblk2 7.3G disk;
";
        let t = parse_stb_telemetry_output(sample, "192.168.1.55");
        assert!(t.booting_from_emmc);
        assert_eq!(t.boot_media_label(), "Internal eMMC");
    }

    #[test]
    fn validates_subnet_prefix_before_scanning() {
        assert!(scan_lan_ssh_hosts("invalid").is_err());
        assert!(scan_lan_ssh_hosts("192.168.1.5").is_err());
    }
}
