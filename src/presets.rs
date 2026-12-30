use crate::models::{
    KnownPackageMeta, PackageCategory, PackageEntry, Preset, PresetExportFile, SafetyTier,
};
use chrono::Local;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

struct RawMeta {
    pkg: &'static str,
    label: &'static str,
    cat: PackageCategory,
    safety: SafetyTier,
    desc: &'static str,
}

const KNOWN_DB: &[RawMeta] = &[
    // ==================== CRITICAL / BOOTLOOP GUARD ====================
    RawMeta {
        pkg: "android",
        label: "Android System Framework",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Inti OS Android. DILARANG dihapus (bootloop).",
    },
    RawMeta {
        pkg: "com.android.systemui",
        label: "System UI",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Antarmuka status bar, notifikasi, lockscreen. DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.android.settings",
        label: "Settings",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Pengaturan sistem Android. DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.miui.securitycenter",
        label: "Xiaomi Security Center",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "SANGAT KRITIS di MIUI/HyperOS — menghapus ini menyebabkan BOOTLOOP.",
    },
    RawMeta {
        pkg: "com.miui.securityadd",
        label: "MIUI Security Add-on",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Modul pendukung Security Center & App Lock HyperOS. Jangan dihapus.",
    },
    RawMeta {
        pkg: "com.xiaomi.finddevice",
        label: "Xiaomi Find Device",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "SANGAT KRITIS di Xiaomi — menghapus ini memicu BOOTLOOP permanen.",
    },
    RawMeta {
        pkg: "com.miui.home",
        label: "HyperOS / MIUI System Launcher",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Launcher & navigasi gesture utama. Menghapus tanpa launcher pengganti menyebabkan sistem macet.",
    },
    RawMeta {
        pkg: "com.miui.global.packageinstaller",
        label: "HyperOS Package Installer",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "SANGAT KRITIS di HyperOS 2/3 — menghapus ini berisiko bootloop & gagal install APK.",
    },
    RawMeta {
        pkg: "com.google.android.packageinstaller",
        label: "Google Package Installer",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Installer APK Android. DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.lbe.security.miui",
        label: "MIUI Permission Manager",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Pengelola izin aplikasi HyperOS. Menghapus ini merusak sistem/bootloop.",
    },
    RawMeta {
        pkg: "com.xiaomi.ugd",
        label: "Updatable GPU Driver",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Driver GPU Xiaomi. Menghapus ini merusak grafis & stabilitas perangkat.",
    },
    RawMeta {
        pkg: "com.mi.globallayout",
        label: "MIUI Global Layout",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Konfigurasi layout home screen HyperOS. Berisiko merusak grid launcher.",
    },
    RawMeta {
        pkg: "com.miui.daemon",
        label: "MIUI Daemon",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Berisiko Force Close berulang (Cloud/Settings) pada HyperOS 2 & 3.",
    },
    RawMeta {
        pkg: "com.xiaomi.joyose",
        label: "Xiaomi Joyose",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Mengatur manajemen thermal/performa chipset & layanan SMS di HyperOS.",
    },
    RawMeta {
        pkg: "com.miui.powerkeeper",
        label: "MIUI PowerKeeper",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Pengelola baterai & refresh rate layar. Menghapus bisa merusak pengaturan layar.",
    },
    RawMeta {
        pkg: "com.google.android.gms",
        label: "Google Play Services",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Layanan inti Google (notifikasi, login, banking). DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.android.vending",
        label: "Google Play Store",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Google Play Store utama. Jangan dihapus.",
    },
    RawMeta {
        pkg: "com.google.android.apps.authenticator2",
        label: "Google Authenticator",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Aplikasi 2FA/OTP — diblokir dari penghapusan tidak sengaja demi keamanan akun.",
    },
    RawMeta {
        pkg: "com.sec.android.app.launcher",
        label: "Samsung One UI Home",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Launcher utama Samsung One UI. DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.samsung.android.fmm",
        label: "Samsung Find My Mobile",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Layanan keamanan Find My Mobile Samsung — terkunci level OS/Device Admin.",
    },
    RawMeta {
        pkg: "com.sec.enterprise.knox.cloudmdm.smdms",
        label: "Samsung Knox Cloud MDM",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Modul keamanan Knox Enterprise Samsung — terkunci level OS (tidak bisa di-uninstall via ADB).",
    },
    RawMeta {
        pkg: "com.samsung.android.kgclient",
        label: "Samsung Knox Guard",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Proteksi Knox Guard Samsung — terkunci level sistem/pembiayaan.",
    },
    RawMeta {
        pkg: "com.payjoy.access",
        label: "PayJoy Financing Device Admin",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Terkunci Device Owner / Pembiayaan — Android menolak keras penghapusan via ADB.",
    },
    RawMeta {
        pkg: "com.google.android.tvlauncher",
        label: "Android TV Home Launcher",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Launcher utama Android TV / STB. DILARANG dihapus tanpa launcher pengganti.",
    },
    RawMeta {
        pkg: "com.google.android.apps.tv.launcherx",
        label: "Google TV Home Launcher",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Launcher utama Google TV / STB. DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.android.tv.settings",
        label: "Android TV Settings",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Pengaturan sistem Android TV / STB (Wi-Fi, HDMI, Bluetooth, ADB). DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.android.launcher",
        label: "System Launcher",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Launcher sistem utama. DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.transsion.XOSLauncher",
        label: "Infinix XOS Launcher",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Launcher utama Infinix XOS. DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.transsion.hilauncher",
        label: "Tecno HiOS Launcher",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Launcher utama Tecno HiOS. DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.oppo.launcher",
        label: "ColorOS System Launcher",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Launcher utama Oppo/Realme ColorOS. DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.bbk.launcher2",
        label: "Vivo System Launcher",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Launcher utama Vivo Funtouch OS. DILARANG dihapus.",
    },
    // ==================== XIAOMI / HYPEROS GAMES & AUTO-INSTALL ====================
    RawMeta {
        pkg: "com.xiaomi.glgm",
        label: "Xiaomi Game Center",
        cat: PackageCategory::Game,
        safety: SafetyTier::Safe,
        desc: "Pusat game bawaan Xiaomi yang menampilkan promo & rekomendasi game.",
    },
    RawMeta {
        pkg: "com.xiaomi.mipicks",
        label: "GetApps (Mi Store)",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Recommended,
        desc: "Toko aplikasi Xiaomi — sumber auto-install game & folder Hot Apps/Games.",
    },
    RawMeta {
        pkg: "com.mi.appfinder",
        label: "Mi App Finder",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Safe,
        desc: "Saran aplikasi & game di pencarian global / app drawer HyperOS.",
    },
    RawMeta {
        pkg: "com.mi.globalminusscreen",
        label: "App Vault",
        cat: PackageCategory::AdsAndTelemetry,
        safety: SafetyTier::Safe,
        desc: "Halaman widget kiri dengan feed iklan, berita & promosi game.",
    },
    RawMeta {
        pkg: "android.autoinstalls.config.Xiaomi.model",
        label: "Play Auto Installs (Xiaomi)",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Safe,
        desc: "Stub konfigurasi untuk menginstal aplikasi/game partner secara otomatis.",
    },
    RawMeta {
        pkg: "com.xiaomi.barrage",
        label: "MIUI Barrage",
        cat: PackageCategory::Game,
        safety: SafetyTier::Safe,
        desc: "Notifikasi teks melayang khusus saat bermain game.",
    },
    RawMeta {
        pkg: "com.nebula.mahjongtile",
        label: "Mahjong Tile (Preinstall Game)",
        cat: PackageCategory::Game,
        safety: SafetyTier::Safe,
        desc: "Game puzzle yang terinstal otomatis melalui GetApps.",
    },
    RawMeta {
        pkg: "com.preff.kb.xm",
        label: "Facemoji / Emoji Keyboard (Xiaomi Preload)",
        cat: PackageCategory::PartnerBloat,
        safety: SafetyTier::Safe,
        desc: "Keyboard Emoji/Facemoji preload partner Xiaomi (sering dilindungi Failure [-1000]). Pastikan Gboard atau keyboard lain tetap aktif; otomatis di-disable jika uninstall ditolak OEM.",
    },
    // ==================== XIAOMI / HYPEROS ADS, TELEMETRY & OEM BLOAT ====================
    RawMeta {
        pkg: "com.miui.msa.global",
        label: "MSA (MIUI System Ads)",
        cat: PackageCategory::AdsAndTelemetry,
        safety: SafetyTier::Safe,
        desc: "Layanan utama penampil iklan di aplikasi bawaan Xiaomi/HyperOS.",
    },
    RawMeta {
        pkg: "com.miui.analytics",
        label: "Xiaomi Analytics",
        cat: PackageCategory::AdsAndTelemetry,
        safety: SafetyTier::Safe,
        desc: "Layanan telemetry dan pengumpulan data iklan di background.",
    },
    RawMeta {
        pkg: "com.miui.android.fashiongallery",
        label: "Wallpaper Carousel (Glance)",
        cat: PackageCategory::AdsAndTelemetry,
        safety: SafetyTier::Safe,
        desc: "Carousel iklan, berita & promosi game di layar kunci (lockscreen).",
    },
    RawMeta {
        pkg: "com.miui.videoplayer",
        label: "Mi Video",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Pemutar video bawaan Xiaomi yang sering mengirim notifikasi iklan.",
    },
    RawMeta {
        pkg: "com.miui.yellowpage",
        label: "Xiaomi Yellow Page",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Direktori nomor/caller ID China yang tidak relevan di luar China.",
    },
    RawMeta {
        pkg: "com.miui.bugreport",
        label: "Mi Bug Report",
        cat: PackageCategory::AdsAndTelemetry,
        safety: SafetyTier::Safe,
        desc: "Pengirim laporan bug & log diagnostik ke server Xiaomi.",
    },
    RawMeta {
        pkg: "com.miui.miservice",
        label: "Services & Feedback",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Aplikasi umpan balik & bantuan layanan Xiaomi.",
    },
    RawMeta {
        pkg: "com.xiaomi.payment",
        label: "Mi Coin / Payment",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Layanan pembayaran Mi Coin untuk tema/store Xiaomi.",
    },
    RawMeta {
        pkg: "com.miui.tsmclient",
        label: "Mi Wallet / Transit CN",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Layanan kartu transportasi NFC khusus China (aman untuk NFC biasa).",
    },
    RawMeta {
        pkg: "com.miui.vsimcore",
        label: "Mi Roaming (vSIM)",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Layanan roaming virtual SIM bawaan Xiaomi.",
    },
    RawMeta {
        pkg: "com.mi.healthglobal",
        label: "Mi Health (System Stub)",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Recommended,
        desc: "Stub kesehatan bawaan (terpisah dari Mi Fitness / com.xiaomi.wearable).",
    },
    RawMeta {
        pkg: "com.miui.hybrid",
        label: "Quick Apps Service Framework",
        cat: PackageCategory::AdsAndTelemetry,
        safety: SafetyTier::Safe,
        desc: "Framework aplikasi instan Xiaomi untuk iklan/game tanpa install.",
    },
    RawMeta {
        pkg: "com.miui.hybrid.accessory",
        label: "Quick Apps Accessory",
        cat: PackageCategory::AdsAndTelemetry,
        safety: SafetyTier::Safe,
        desc: "Komponen pendukung Quick Apps Xiaomi.",
    },
    RawMeta {
        pkg: "com.miui.player",
        label: "Mi Music",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Caution,
        desc: "Pemutar musik bawaan Xiaomi. Cek apakah Anda masih sering memakainya.",
    },
    RawMeta {
        pkg: "com.mi.globalbrowser",
        label: "Mi Browser",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Caution,
        desc: "Browser bawaan Xiaomi. Hapus hanya jika sudah pakai Chrome/Firefox.",
    },
    RawMeta {
        pkg: "cn.wps.xiaomi.abroad.lite",
        label: "Mi Doc Viewer (WPS Lite)",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Caution,
        desc: "Penampil dokumen PDF/Office bawaan Xiaomi. Pastikan ada pengganti sebelum hapus.",
    },
    RawMeta {
        pkg: "com.miui.cleaner",
        label: "Xiaomi Cleaner",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Caution,
        desc: "Pembersih cache bawaan (terintegrasi di tombol Cleaner Security).",
    },
    RawMeta {
        pkg: "com.xiaomi.discover",
        label: "System Apps Updater",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Caution,
        desc: "Pembaru aplikasi sistem Xiaomi. Hapus hanya jika tidak ingin update app bawaan.",
    },
    RawMeta {
        pkg: "com.miui.cloudbackup",
        label: "Xiaomi Cloud Backup",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Caution,
        desc: "Backup ke Xiaomi Cloud. Hapus jika hanya memakai Google Backup.",
    },
    RawMeta {
        pkg: "com.miui.micloudsync",
        label: "Xiaomi Cloud Sync",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Caution,
        desc: "Sinkronisasi Xiaomi Cloud.",
    },
    RawMeta {
        pkg: "com.miui.compass",
        label: "Xiaomi Compass",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Caution,
        desc: "Aplikasi kompas bawaan Xiaomi.",
    },
    RawMeta {
        pkg: "com.xiaomi.midrop",
        label: "ShareMe (Mi Drop)",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Caution,
        desc: "Aplikasi transfer file Wi-Fi buatan Xiaomi.",
    },
    RawMeta {
        pkg: "com.xiaomi.scanner",
        label: "Xiaomi Scanner",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Caution,
        desc: "Pemindai QR & dokumen bawaan Xiaomi.",
    },
    // ==================== TRANSSION (INFINIX / TECNO / ITEL) BLOAT ====================
    RawMeta {
        pkg: "com.transsion.aha.games",
        label: "AHA Games (Transsion)",
        cat: PackageCategory::Game,
        safety: SafetyTier::Safe,
        desc: "Pusat game promosi & auto-install game di Infinix/Tecno/Itel.",
    },
    RawMeta {
        pkg: "com.transsion.phoenix",
        label: "Phoenix Browser",
        cat: PackageCategory::AdsAndTelemetry,
        safety: SafetyTier::Safe,
        desc: "Browser bawaan Infinix/Tecno yang agresif mengirim notifikasi iklan.",
    },
    RawMeta {
        pkg: "com.transsion.sk",
        label: "Palm Store (Transsion)",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Recommended,
        desc: "Toko aplikasi bawaan Transsion (sumber folder Hot Apps & Hot Games).",
    },
    RawMeta {
        pkg: "com.transsion.carlcare",
        label: "Carlcare",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Aplikasi layanan purna jual & promo Transsion.",
    },
    RawMeta {
        pkg: "com.transsion.wezone",
        label: "WeZone",
        cat: PackageCategory::Game,
        safety: SafetyTier::Safe,
        desc: "Layanan game multiplayer/promo bawaan Transsion.",
    },
    RawMeta {
        pkg: "com.transsion.hiparty",
        label: "HiParty",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Aplikasi party music bawaan Tecno/Infinix.",
    },
    RawMeta {
        pkg: "com.transsion.aivoiceassistant",
        label: "Folax / Ella Voice Assistant",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Recommended,
        desc: "Asisten suara bawaan Infinix/Tecno.",
    },
    RawMeta {
        pkg: "com.transsion.magicshow",
        label: "Magic Show / Visha",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Aplikasi hiburan/video promosi bawaan Transsion.",
    },
    RawMeta {
        pkg: "com.transsion.boomplay",
        label: "Boomplay Music",
        cat: PackageCategory::PartnerBloat,
        safety: SafetyTier::Safe,
        desc: "Aplikasi streaming musik preinstall Transsion.",
    },
    RawMeta {
        pkg: "com.afmobi.boomplayer",
        label: "Boomplay (Preinstall)",
        cat: PackageCategory::PartnerBloat,
        safety: SafetyTier::Safe,
        desc: "Aplikasi musik preinstall Transsion.",
    },
    // ==================== UNIVERSAL PARTNER & ADS BLOAT ====================
    RawMeta {
        pkg: "com.amazon.appmanager",
        label: "Amazon App Manager",
        cat: PackageCategory::PartnerBloat,
        safety: SafetyTier::Safe,
        desc: "Installer preinstall Amazon di background.",
    },
    RawMeta {
        pkg: "com.amazon.mShop.android.shopping",
        label: "Amazon Shopping (Preinstall)",
        cat: PackageCategory::PartnerBloat,
        safety: SafetyTier::Safe,
        desc: "Aplikasi belanja Amazon bawaan pabrik.",
    },
    RawMeta {
        pkg: "com.facebook.services",
        label: "Meta Services",
        cat: PackageCategory::PartnerBloat,
        safety: SafetyTier::Safe,
        desc: "Layanan preinstall/update background Meta (aman untuk FB/IG/WhatsApp).",
    },
    RawMeta {
        pkg: "com.facebook.appmanager",
        label: "Meta App Manager",
        cat: PackageCategory::PartnerBloat,
        safety: SafetyTier::Safe,
        desc: "Pengelola instalasi background Meta (aman untuk FB/IG/WhatsApp).",
    },
    RawMeta {
        pkg: "com.facebook.system",
        label: "Meta App Installer",
        cat: PackageCategory::PartnerBloat,
        safety: SafetyTier::Safe,
        desc: "Installer sistem Meta di background (aman untuk FB/IG/WhatsApp).",
    },
    RawMeta {
        pkg: "com.ironsrc.aura.tmo",
        label: "IronSource Aura AppCloud",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Safe,
        desc: "Penginstal game/aplikasi promosi otomatis (AppCloud).",
    },
    RawMeta {
        pkg: "com.aura.oobe.samsung",
        label: "Samsung AppCloud (Aura)",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Safe,
        desc: "Penginstal game/aplikasi promosi otomatis di perangkat Samsung.",
    },
    RawMeta {
        pkg: "com.aura.oobe.samsung.gl",
        label: "Samsung AppCloud Global",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Safe,
        desc: "Penginstal game/aplikasi promosi otomatis global.",
    },
    RawMeta {
        pkg: "com.dti.folderlauncher",
        label: "Mobile Services Manager / AppFlash",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Safe,
        desc: "Promosi game & auto-install aplikasi operator/partner.",
    },
    // ==================== GOOGLE & MICROSOFT OPTIONAL ====================
    RawMeta {
        pkg: "com.microsoft.appmanager",
        label: "Link to Windows",
        cat: PackageCategory::MicrosoftOptional,
        safety: SafetyTier::Recommended,
        desc: "Sinkronisasi HP ke PC Windows (tidak diperlukan jika memakai Mac/Linux).",
    },
    RawMeta {
        pkg: "com.microsoft.deviceintegrationservice",
        label: "Microsoft Device Integration",
        cat: PackageCategory::MicrosoftOptional,
        safety: SafetyTier::Recommended,
        desc: "Layanan pendukung Link to Windows.",
    },
    RawMeta {
        pkg: "com.microsoftsdk.crossdeviceservicebroker",
        label: "Microsoft Cross-Device Broker",
        cat: PackageCategory::MicrosoftOptional,
        safety: SafetyTier::Recommended,
        desc: "Broker latar belakang Link to Windows.",
    },
    RawMeta {
        pkg: "com.google.android.videos",
        label: "Google TV",
        cat: PackageCategory::GoogleOptional,
        safety: SafetyTier::Safe,
        desc: "Aplikasi film & TV Google bawaan.",
    },
    RawMeta {
        pkg: "com.google.android.apps.youtube.music",
        label: "YouTube Music",
        cat: PackageCategory::GoogleOptional,
        safety: SafetyTier::Safe,
        desc: "Layanan streaming musik YouTube bawaan.",
    },
    RawMeta {
        pkg: "com.google.android.apps.subscriptions.red",
        label: "Google One",
        cat: PackageCategory::GoogleOptional,
        safety: SafetyTier::Safe,
        desc: "Aplikasi manajemen langganan penyimpanan Google One.",
    },
    RawMeta {
        pkg: "com.google.android.apps.wellbeing",
        label: "Digital Wellbeing",
        cat: PackageCategory::GoogleOptional,
        safety: SafetyTier::Recommended,
        desc: "Pemantau durasi penggunaan layar Google.",
    },
    RawMeta {
        pkg: "com.google.android.apps.tachyon",
        label: "Google Meet",
        cat: PackageCategory::GoogleOptional,
        safety: SafetyTier::Caution,
        desc: "Aplikasi video call Google Meet.",
    },
    RawMeta {
        pkg: "com.google.android.feedback",
        label: "Google Feedback Agent",
        cat: PackageCategory::AdsAndTelemetry,
        safety: SafetyTier::Safe,
        desc: "Pengirim feedback error ke Google.",
    },
    RawMeta {
        pkg: "com.android.dreams.basic",
        label: "Basic Daydreams",
        cat: PackageCategory::GoogleOptional,
        safety: SafetyTier::Safe,
        desc: "Screensaver bawaan Android.",
    },
    RawMeta {
        pkg: "com.android.dreams.phototable",
        label: "Photo Screensavers",
        cat: PackageCategory::GoogleOptional,
        safety: SafetyTier::Safe,
        desc: "Screensaver galeri foto bawaan.",
    },
    RawMeta {
        pkg: "com.android.bookmarkprovider",
        label: "Bookmark Provider",
        cat: PackageCategory::GoogleOptional,
        safety: SafetyTier::Safe,
        desc: "Penyedia bookmark bawaan browser lama.",
    },
    RawMeta {
        pkg: "com.android.providers.partnerbookmarks",
        label: "Partner Bookmarks",
        cat: PackageCategory::PartnerBloat,
        safety: SafetyTier::Safe,
        desc: "Bookmark promosi partner pabrikan/operator.",
    },
    // ==================== SAMSUNG ONE UI BLOAT ====================
    RawMeta {
        pkg: "com.samsung.android.game.gamehome",
        label: "Samsung Gaming Hub",
        cat: PackageCategory::Game,
        safety: SafetyTier::Safe,
        desc: "Launcher & promosi game bawaan Samsung.",
    },
    RawMeta {
        pkg: "com.samsung.android.app.spage",
        label: "Samsung Free",
        cat: PackageCategory::AdsAndTelemetry,
        safety: SafetyTier::Safe,
        desc: "Feed berita, game instan & iklan di layar kiri Samsung.",
    },
    RawMeta {
        pkg: "com.samsung.android.bixby.agent",
        label: "Bixby Voice",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Recommended,
        desc: "Asisten suara Bixby bawaan Samsung.",
    },
    RawMeta {
        pkg: "com.samsung.android.arzone",
        label: "Samsung AR Zone",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Aplikasi AR Emoji/Doodle bawaan Samsung.",
    },
    RawMeta {
        pkg: "com.samsung.sree",
        label: "Samsung Global Goals",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Aplikasi donasi iklan bawaan Samsung.",
    },
    RawMeta {
        pkg: "com.samsung.android.kidsinstaller",
        label: "Samsung Kids Installer",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Installer mode anak Samsung.",
    },
    RawMeta {
        pkg: "com.samsung.android.app.tips",
        label: "Samsung Tips",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Tips & promosi fitur Samsung.",
    },
    // ==================== OPPO / REALME / COLOROS BLOAT ====================
    RawMeta {
        pkg: "com.heytap.market",
        label: "App Market (HeyTap)",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Recommended,
        desc: "Toko aplikasi Oppo/Realme yang sering mendorong auto-install game.",
    },
    RawMeta {
        pkg: "com.nearme.gamecenter",
        label: "Game Center (ColorOS)",
        cat: PackageCategory::Game,
        safety: SafetyTier::Safe,
        desc: "Pusat game & promosi game bawaan Oppo/Realme.",
    },
    RawMeta {
        pkg: "com.oplus.games",
        label: "OPlus Games",
        cat: PackageCategory::Game,
        safety: SafetyTier::Safe,
        desc: "Hub game bawaan ColorOS/OxygenOS.",
    },
    RawMeta {
        pkg: "com.heytap.browser",
        label: "HeyTap Browser",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Browser bawaan ColorOS dengan notifikasi iklan.",
    },
    RawMeta {
        pkg: "com.glance.internet",
        label: "Glance for Realme/Oppo",
        cat: PackageCategory::AdsAndTelemetry,
        safety: SafetyTier::Safe,
        desc: "Iklan & berita layar kunci Glance.",
    },
    RawMeta {
        pkg: "com.finshell.fin",
        label: "FinShell Pay",
        cat: PackageCategory::PartnerBloat,
        safety: SafetyTier::Safe,
        desc: "Aplikasi keuangan partner bawaan Oppo/Realme.",
    },
    // ==================== VIVO FUNTOUCH OS BLOAT ====================
    RawMeta {
        pkg: "com.vivo.appstore",
        label: "V-Appstore",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Recommended,
        desc: "Toko aplikasi Vivo yang mendorong folder Hot Games/Apps.",
    },
    RawMeta {
        pkg: "com.vivo.game",
        label: "Vivo Game Center",
        cat: PackageCategory::Game,
        safety: SafetyTier::Safe,
        desc: "Pusat game bawaan Vivo.",
    },
    RawMeta {
        pkg: "com.vivo.browser",
        label: "Vivo Browser",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Browser bawaan Vivo.",
    },
    RawMeta {
        pkg: "com.vivo.globalsearch",
        label: "Vivo Global Search",
        cat: PackageCategory::AdsAndTelemetry,
        safety: SafetyTier::Safe,
        desc: "Pencarian global dengan saran iklan & game.",
    },
    // ==================== CAR HEAD UNIT CRITICAL HARDWARE SHIELD ====================
    RawMeta {
        pkg: "com.google.android.projection.gearhead",
        label: "Android Auto",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Layanan inti Android Auto — DIKUNCI agar koneksi Android Auto Head Unit tetap berjalan.",
    },
    RawMeta {
        pkg: "com.zjinnova.zlink",
        label: "ZLink (Apple CarPlay / Android Auto)",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Bridge Apple CarPlay & Android Auto pada Head Unit mobil — DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.zjinnova.zlink5",
        label: "ZLink5 (Apple CarPlay / Android Auto)",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Bridge Apple CarPlay & Android Auto (ZLink5) — DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.carlink",
        label: "CarLink (CarPlay / Android Auto)",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Bridge Apple CarPlay & Android Auto pada Head Unit FYT/TS10 — DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.carlink.carlink",
        label: "CarLink 2.0 (CarPlay / Android Auto)",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Bridge CarLink 2.0 CarPlay/Android Auto — DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.tlink.tlink",
        label: "TLink (CarPlay / Android Auto)",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Bridge TLink Apple CarPlay & Android Auto — DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.suding.speedplay",
        label: "SpeedPlay (CarPlay / Android Auto)",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Bridge SpeedPlay Apple CarPlay & Android Auto — DILARANG dihapus.",
    },
    RawMeta {
        pkg: "cn.manstep.phonemirrorBox",
        label: "AutoKit (Carlinkit CarPlay/AA)",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Layanan dongle CarPlay/Android Auto AutoKit — DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.abaltatech.wlclient",
        label: "Pioneer WebLink Host",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Proyeksi layar & integrasi aplikasi Pioneer Head Unit — DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.android.bluetooth",
        label: "Bluetooth Core (Hands-Free & A2DP)",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Stack Bluetooth panggilan bebas genggam & streaming audio — DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.syu.ms",
        label: "FYT/SYU Main MCU Service",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Layanan inti MCU, CANBUS, kontrol kemudi (SWC), amplifier & tombol fisik Head Unit FYT — DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.ts.MainUI",
        label: "Topway TS10/TS18 MainUI & MCU Bridge",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Layanan inti Radio, Bluetooth, CANBUS, kontrol setir & kamera mundur Topway — DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.tw.service",
        label: "Topway MCU/CANBUS Service",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Bridge MCU, CANBUS & kontrol kemudi Head Unit — DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.android.fmradio",
        label: "FM Radio Tuner",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Aplikasi tuner Radio FM bawaan Head Unit — DILARANG dihapus.",
    },
    RawMeta {
        pkg: "com.google.android.apps.maps",
        label: "Google Maps (Navigasi GPS)",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Peta & navigasi GPS utama (termasuk peta offline) — DIKUNCI aman.",
    },
    RawMeta {
        pkg: "com.waze",
        label: "Waze GPS Navigation",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Aplikasi navigasi mobil Waze — DIKUNCI aman.",
    },
    RawMeta {
        pkg: "com.nng.igoprimoisr.javaclient",
        label: "iGO Offline GPS Navigation",
        cat: PackageCategory::SystemCore,
        safety: SafetyTier::Critical,
        desc: "Peta navigasi GPS offline bawaan Head Unit — DIKUNCI aman.",
    },
    // ==================== CAR HEAD UNIT SAFE BLOATWARE ====================
    RawMeta {
        pkg: "com.tencent.android.qqdownloader",
        label: "Tencent MyApp Store (China)",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Recommended,
        desc: "Toko aplikasi China bawaan Head Unit aftermarket yang memicu notifikasi/iklan.",
    },
    RawMeta {
        pkg: "com.baidu.appsearch",
        label: "Baidu App Store (China)",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Recommended,
        desc: "Toko aplikasi China bawaan Head Unit aftermarket.",
    },
    RawMeta {
        pkg: "com.qihoo.appstore",
        label: "360 Mobile Assistant (China)",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Recommended,
        desc: "Toko aplikasi & iklan China bawaan Head Unit.",
    },
    RawMeta {
        pkg: "com.wandoujia.phoenix2",
        label: "Wandoujia App Store (China)",
        cat: PackageCategory::StoreAndAutoInstall,
        safety: SafetyTier::Recommended,
        desc: "Toko aplikasi China pra-instal pada Head Unit Android.",
    },
    RawMeta {
        pkg: "com.autonavi.amapauto",
        label: "AutoNavi / Gaode Map (China)",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Peta mobil khusus daratan China (tidak dipakai di luar China; GPS & Google Maps/Waze/iGO tetap utuh).",
    },
    RawMeta {
        pkg: "com.baidu.navi",
        label: "Baidu Car Navigation (China)",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Navigasi khusus China bawaan firmware Head Unit.",
    },
    RawMeta {
        pkg: "com.baidu.carlife",
        label: "Baidu CarLife (China)",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Proyeksi ponsel khusus China (Apple CarPlay & Android Auto tetap utuh).",
    },
    RawMeta {
        pkg: "com.kugou.android.auto",
        label: "KuGou Music Auto (China)",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Streaming musik China bawaan Head Unit.",
    },
    RawMeta {
        pkg: "com.kuwo.kwmusiccar",
        label: "KuWo Music Car (China)",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Aplikasi musik China bawaan Head Unit.",
    },
    RawMeta {
        pkg: "com.ximalaya.ting.android.car",
        label: "Ximalaya Car Audio (China)",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Podcast/audiobook China bawaan Head Unit.",
    },
    RawMeta {
        pkg: "com.tencent.qqmusiccar",
        label: "QQ Music Car (China)",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Streaming musik China bawaan Head Unit.",
    },
    RawMeta {
        pkg: "com.sogou.input",
        label: "Sogou Chinese Keyboard",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Keyboard bahasa China bawaan Head Unit (pastikan Gboard/AOSP Keyboard tersedia).",
    },
    RawMeta {
        pkg: "com.iflytek.inputmethod",
        label: "iFlyTek Chinese Keyboard",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Keyboard China bawaan Head Unit.",
    },
    RawMeta {
        pkg: "com.txznet.adapter",
        label: "TXZ Chinese Voice Assistant",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Asisten suara China di latar belakang Head Unit (hemat RAM & CPU).",
    },
    RawMeta {
        pkg: "com.aispeech.aios",
        label: "AISpeech Chinese Voice",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Asisten suara berbahasa China bawaan firmware HU.",
    },
    RawMeta {
        pkg: "com.topway.speech",
        label: "Topway Chinese Voice",
        cat: PackageCategory::OemBloat,
        safety: SafetyTier::Safe,
        desc: "Layanan perintah suara bawaan China yang boros RAM di background.",
    },
];

/// Pattern-based Critical Protection Shield for Android Car Head Units (Pioneer, FYT/SYU,
/// Topway TS10/TS18, XYAuto, etc.) so vehicle hardware bridges can NEVER be accidentally deleted
/// even on custom/variant firmware package names.
fn lookup_car_hu_critical_guard(package_name: &str) -> Option<KnownPackageMeta> {
    let low = package_name.to_lowercase();

    // 1. Apple CarPlay & Android Auto bridges
    let carplay_aa = [
        "zlink",
        "carlink",
        "tlink",
        "speedplay",
        "phonemirrorbox",
        "autokit",
        "carplay",
        "androidauto",
        "gearhead",
        "weblink",
    ];
    if carplay_aa.iter().any(|k| low.contains(k)) {
        return Some(KnownPackageMeta {
            package_name: package_name.to_string(),
            label: "CarPlay / Android Auto Bridge (Protected)".into(),
            category: PackageCategory::SystemCore,
            safety: SafetyTier::Critical,
            description: "Perisai Car Head Unit: melindungi koneksi Apple CarPlay & Android Auto agar tidak rusak.".into(),
            from_uad: false,
        });
    }

    // 2. Vehicle MCU, CANBUS, Steering Wheel Control (SWC), FM Radio, Bluetooth, Reverse Cam/AVM, DSP/EQ, Video Out
    let car_hw_prefixes = [
        "com.syu.ms",
        "com.syu.canbus",
        "com.syu.steer",
        "com.syu.radio",
        "com.syu.bt",
        "com.syu.eq",
        "com.syu.avm",
        "com.syu.dvr",
        "com.syu.aux",
        "com.syu.videoout",
        "com.syu.car",
        "com.syu.settings",
        "com.syu.launcher",
        "com.ts.mainui",
        "com.ts.can",
        "com.ts.radio",
        "com.ts.bt",
        "com.ts.eq",
        "com.ts.backcar",
        "com.ts.launcher",
        "com.tw.service",
        "com.tw.mcu",
        "com.tw.canbus",
        "com.tw.radio",
        "com.tw.bt",
        "com.tw.eq",
        "com.tw.backcar",
        "com.tw.launcher",
        "com.xyauto.canbus",
        "com.xyauto.radio",
        "com.xyauto.bt",
        "com.xyauto.eq",
        "com.xyauto.avm",
        "com.xyauto.dvr",
        "com.xyauto.settings",
        "com.xyauto.launcher",
        "com.qf.mcu",
        "com.qf.canbus",
        "com.qf.radio",
        "com.qf.bt",
        "com.atc.canbus",
        "com.atc.radio",
        "com.forfan.swc",
        "com.hiworld.",
        "com.raise.",
        "com.simplesoft.",
        "com.pioneer.",
        "com.android.car.",
    ];
    if car_hw_prefixes.iter().any(|p| low.starts_with(p))
        || low.contains(".canbus")
        || low.contains(".backcar")
        || low.contains(".videoout")
        || low.ends_with(".swc")
        || low.ends_with(".mcu")
    {
        return Some(KnownPackageMeta {
            package_name: package_name.to_string(),
            label: "Car Head Unit Hardware Bridge (Protected)".into(),
            category: PackageCategory::SystemCore,
            safety: SafetyTier::Critical,
            description: "Perisai Car Head Unit: melindungi MCU, CANBUS, kontrol kemudi (SWC), Radio FM, Bluetooth, DSP/EQ, kamera mundur & output video.".into(),
            from_uad: false,
        });
    }

    // 3. Device Admin / Financing Lock / OEM Knox Security Guard (prevents PM_UNINSTALL_FAILED / PM_RESTORE_FAILED)
    let admin_prefixes = [
        "com.payjoy.",
        "com.sec.enterprise.knox.",
        "com.samsung.klmsagent",
        "com.samsung.android.kgclient",
        "com.trustonic.",
        "com.google.android.apps.work.clouddpc",
    ];
    if admin_prefixes.iter().any(|p| low.starts_with(p)) {
        return Some(KnownPackageMeta {
            package_name: package_name.to_string(),
            label: "Device Admin / OEM Security Lock (Protected)".into(),
            category: PackageCategory::SystemCore,
            safety: SafetyTier::Critical,
            description: "Terkunci Device Admin / Pembiayaan / Keamanan OEM — diblokir agar tidak gagal uninstall atau memicu kunci perangkat.".into(),
            from_uad: false,
        });
    }

    // 4. Android TV / Amlogic STB Core Hardware Bridge (HDMI, CEC, Display, Remote)
    let stb_hw_prefixes = [
        "com.droidlogic.",
        "com.amlogic.",
        "com.google.android.tungsten.",
        "com.android.tv.settings",
    ];
    if stb_hw_prefixes.iter().any(|p| low.starts_with(p)) {
        return Some(KnownPackageMeta {
            package_name: package_name.to_string(),
            label: "STB / Android TV Hardware Core (Protected)".into(),
            category: PackageCategory::SystemCore,
            safety: SafetyTier::Critical,
            description: "Perisai STB / Android TV: melindungi output HDMI, HDMI-CEC, pengaturan display & remote control.".into(),
            from_uad: false,
        });
    }

    None
}

pub fn lookup_package_meta(package_name: &str) -> Option<KnownPackageMeta> {
    if let Some(meta) = KNOWN_DB.iter().find(|m| m.pkg == package_name) {
        return Some(KnownPackageMeta {
            package_name: meta.pkg.to_string(),
            label: meta.label.to_string(),
            category: meta.cat,
            safety: meta.safety,
            description: meta.desc.to_string(),
            from_uad: false,
        });
    }
    lookup_car_hu_critical_guard(package_name)
}

/// Priority lookup:
/// 1. ColkeApp built-in Critical locks ALWAYS win (cannot be overridden by external JSON).
/// 2. ColkeApp built-in curated rules.
/// 3. Optional community UAD-ng database (1,500+ packages).
pub fn lookup_package_meta_with_uad(
    package_name: &str,
    uad_db: &HashMap<String, KnownPackageMeta>,
) -> Option<KnownPackageMeta> {
    if let Some(builtin) = lookup_package_meta(package_name) {
        return Some(builtin);
    }
    uad_db.get(package_name).cloned()
}

pub fn detect_auto_game_or_bloat(
    pkg: &str,
    is_system: bool,
    is_game_flag: bool,
    installer: Option<&str>,
) -> Option<String> {
    if let Some(meta) = lookup_package_meta(pkg)
        && meta.safety == SafetyTier::Critical
    {
        return None;
    }

    let lower = pkg.to_lowercase();
    let oem_store_installers = [
        "com.xiaomi.mipicks",
        "com.xiaomi.glgm",
        "com.heytap.market",
        "com.vivo.appstore",
        "com.transsion.sk",
        "com.transsion.aha.games",
        "com.aura.oobe",
        "com.ironsrc.aura",
    ];

    if !is_system {
        if let Some(inst) = installer {
            let is_oem_store = oem_store_installers.iter().any(|s| inst.starts_with(s));
            let is_oem_util = lower.starts_with("com.miui.")
                || lower.starts_with("com.xiaomi.")
                || lower.starts_with("com.android.");
            if is_oem_store && !is_oem_util {
                return Some(format!(
                    "Auto-installed via {inst} (game / partner bloat candidate)"
                ));
            }
        }
        if is_game_flag {
            return Some("Android GAME flag detected (IS_GAME / category=GAME)".to_string());
        }
        let game_hints = [
            "mahjong",
            "solitaire",
            "blockblast",
            "candycrush",
            "bubbleshooter",
            "slot",
            "casino",
            "domino",
            "ludo",
            "puzzle.tile",
            "royalmatch",
            "woodoku",
            "merge",
            "subwaysurf",
            "freefire",
            "mobile.legends",
        ];
        if game_hints.iter().any(|kw| lower.contains(kw)) {
            return Some("Game package pattern detected".to_string());
        }
    }

    None
}

pub fn builtin_presets() -> Vec<Preset> {
    vec![
        Preset {
            id: "xiaomi_antigame".into(),
            name: "Anti-Game & Auto-Install Killer".into(),
            subtitle: "Xiaomi / Redmi / POCO (HyperOS & MIUI)".into(),
            description: "Removes auto-installed games (e.g. Mahjong Tile from GetApps), Game Center, GetApps, App Finder, App Vault, Play Auto Installs, and MIUI Barrage.".into(),
            target_brands: vec!["xiaomi".into()],
            packages: vec![
                "com.xiaomi.glgm".into(),
                "com.xiaomi.mipicks".into(),
                "com.mi.appfinder".into(),
                "com.mi.globalminusscreen".into(),
                "android.autoinstalls.config.Xiaomi.model".into(),
                "com.xiaomi.barrage".into(),
                "com.miui.hybrid".into(),
                "com.miui.hybrid.accessory".into(),
            ],
            include_auto_detected_games: true,
            is_custom: false,
        },
        Preset {
            id: "xiaomi_safe_clean".into(),
            name: "Xiaomi / HyperOS Safe Clean (Recommended)".into(),
            subtitle: "Full safe cleanup — Games, MSA Ads, Analytics, Wallpaper Carousel".into(),
            description: "Cleans game promoters, MSA system ads, Analytics, Wallpaper Carousel/Glance, Mi Video, Yellow Page, Bug Report, Mi Payment/TSM/vSIM, Amazon AppManager, and Meta Services. 100% safe on HyperOS 2 & 3.".into(),
            target_brands: vec!["xiaomi".into()],
            packages: vec![
                "com.xiaomi.glgm".into(),
                "com.xiaomi.mipicks".into(),
                "com.mi.appfinder".into(),
                "com.mi.globalminusscreen".into(),
                "android.autoinstalls.config.Xiaomi.model".into(),
                "com.xiaomi.barrage".into(),
                "com.miui.hybrid".into(),
                "com.miui.hybrid.accessory".into(),
                "com.miui.msa.global".into(),
                "com.miui.analytics".into(),
                "com.miui.android.fashiongallery".into(),
                "com.miui.videoplayer".into(),
                "com.miui.yellowpage".into(),
                "com.miui.bugreport".into(),
                "com.miui.miservice".into(),
                "com.xiaomi.payment".into(),
                "com.miui.tsmclient".into(),
                "com.miui.vsimcore".into(),
                "com.mi.healthglobal".into(),
                "com.amazon.appmanager".into(),
                "com.facebook.services".into(),
                "com.facebook.appmanager".into(),
                "com.facebook.system".into(),
            ],
            include_auto_detected_games: true,
            is_custom: false,
        },
        Preset {
            id: "transsion_safe".into(),
            name: "Infinix / Tecno / Itel (Transsion) Safe Clean".into(),
            subtitle: "XOS / HiOS — AHA Games, Phoenix Browser, Palm Store, Carlcare".into(),
            description: "Cleans aggressive ad browsers, AHA Games, Palm Store auto-installers, Boomplay, and partner bloat on Infinix, Tecno, and Itel devices while protecting XOS/HiOS launchers.".into(),
            target_brands: vec!["transsion".into()],
            packages: vec![
                "com.transsion.aha.games".into(),
                "com.transsion.phoenix".into(),
                "com.transsion.sk".into(),
                "com.transsion.carlcare".into(),
                "com.transsion.wezone".into(),
                "com.transsion.hiparty".into(),
                "com.transsion.aivoiceassistant".into(),
                "com.transsion.magicshow".into(),
                "com.transsion.boomplay".into(),
                "com.afmobi.boomplayer".into(),
                "com.facebook.services".into(),
                "com.facebook.appmanager".into(),
                "com.facebook.system".into(),
            ],
            include_auto_detected_games: true,
            is_custom: false,
        },
        Preset {
            id: "google_ms_light".into(),
            name: "Google & Microsoft Light Clean".into(),
            subtitle: "All Android — Link to Windows, Google TV, YT Music, Google One".into(),
            description: "Removes rarely used Google & Microsoft preinstalls without touching Play Store, Play Services, Gmail, Maps, or YouTube.".into(),
            target_brands: vec!["all".into()],
            packages: vec![
                "com.microsoft.appmanager".into(),
                "com.microsoft.deviceintegrationservice".into(),
                "com.microsoftsdk.crossdeviceservicebroker".into(),
                "com.google.android.videos".into(),
                "com.google.android.apps.youtube.music".into(),
                "com.google.android.apps.subscriptions.red".into(),
                "com.google.android.apps.wellbeing".into(),
                "com.google.android.feedback".into(),
                "com.android.dreams.basic".into(),
                "com.android.dreams.phototable".into(),
                "com.android.bookmarkprovider".into(),
            ],
            include_auto_detected_games: false,
            is_custom: false,
        },
        Preset {
            id: "universal_games_partner".into(),
            name: "Universal Games & Partner Bloat".into(),
            subtitle: "Multi-Brand — Auto-detect games + Meta/Amazon/AppCloud".into(),
            description: "Works on any Android brand: removes detected games plus Meta background installers, Amazon bloat, and IronSource/Aura AppCloud.".into(),
            target_brands: vec!["all".into()],
            packages: vec![
                "com.amazon.appmanager".into(),
                "com.amazon.mShop.android.shopping".into(),
                "com.facebook.services".into(),
                "com.facebook.appmanager".into(),
                "com.facebook.system".into(),
                "com.ironsrc.aura.tmo".into(),
                "com.aura.oobe.samsung".into(),
                "com.aura.oobe.samsung.gl".into(),
                "com.dti.folderlauncher".into(),
            ],
            include_auto_detected_games: true,
            is_custom: false,
        },
        Preset {
            id: "samsung_safe".into(),
            name: "Samsung One UI Safe Clean".into(),
            subtitle: "Samsung Galaxy — Gaming Hub, Samsung Free, Bixby, AR Zone, AppCloud".into(),
            description: "Safely removes Samsung Galaxy bloatware without touching Knox, Samsung Pass, or One UI essentials.".into(),
            target_brands: vec!["samsung".into()],
            packages: vec![
                "com.samsung.android.game.gamehome".into(),
                "com.samsung.android.app.spage".into(),
                "com.samsung.android.bixby.agent".into(),
                "com.samsung.android.arzone".into(),
                "com.samsung.sree".into(),
                "com.samsung.android.kidsinstaller".into(),
                "com.samsung.android.app.tips".into(),
                "com.aura.oobe.samsung".into(),
                "com.aura.oobe.samsung.gl".into(),
                "com.facebook.services".into(),
                "com.facebook.appmanager".into(),
                "com.facebook.system".into(),
            ],
            include_auto_detected_games: true,
            is_custom: false,
        },
        Preset {
            id: "coloros_safe".into(),
            name: "Oppo / Realme / ColorOS Safe Clean".into(),
            subtitle: "ColorOS / Realme UI — App Market, Game Center, Glance, FinShell".into(),
            description: "Stops game auto-installs and lockscreen Glance ads on Oppo, Realme, and OnePlus ColorOS devices.".into(),
            target_brands: vec!["oppo".into()],
            packages: vec![
                "com.heytap.market".into(),
                "com.nearme.gamecenter".into(),
                "com.oplus.games".into(),
                "com.heytap.browser".into(),
                "com.glance.internet".into(),
                "com.finshell.fin".into(),
                "com.facebook.services".into(),
                "com.facebook.appmanager".into(),
                "com.facebook.system".into(),
            ],
            include_auto_detected_games: true,
            is_custom: false,
        },
        Preset {
            id: "carhu_safe_clean".into(),
            name: "Car Head Unit Safe Clean (Pioneer / FYT / TS10)".into(),
            subtitle: "Android 14 Head Unit — Hapus Bloat China, Adware & Layanan HP Tak Terpakai".into(),
            description: "Membersihkan toko aplikasi China, peta/musik China, asisten suara China & bloat latar belakang pada Head Unit 9\"/10\" tanpa menyentuh Apple CarPlay, Android Auto, GPS/Peta Offline, Radio FM, Bluetooth Hands-Free, Kontrol Kemudi (SWC/CANBUS), Dual USB & Output Video.".into(),
            target_brands: vec!["carhu".into(), "all".into()],
            packages: vec![
                "com.tencent.android.qqdownloader".into(),
                "com.baidu.appsearch".into(),
                "com.qihoo.appstore".into(),
                "com.wandoujia.phoenix2".into(),
                "com.autonavi.amapauto".into(),
                "com.baidu.navi".into(),
                "com.baidu.carlife".into(),
                "com.kugou.android.auto".into(),
                "com.kuwo.kwmusiccar".into(),
                "com.ximalaya.ting.android.car".into(),
                "com.tencent.qqmusiccar".into(),
                "com.txznet.adapter".into(),
                "com.aispeech.aios".into(),
                "com.topway.speech".into(),
                "com.android.dreams.basic".into(),
                "com.android.dreams.phototable".into(),
                "com.android.egg".into(),
                "com.android.printspooler".into(),
                "com.android.bips".into(),
                "com.android.bookmarkprovider".into(),
                "com.android.providers.partnerbookmarks".into(),
                "com.android.wallpaper.livepicker".into(),
                "com.google.android.feedback".into(),
                "com.google.android.videos".into(),
                "com.google.android.apps.books".into(),
                "com.google.android.apps.magazines".into(),
                "com.google.android.apps.tachyon".into(),
                "com.google.android.apps.wellbeing".into(),
                "com.google.android.marvin.talkback".into(),
                "com.facebook.services".into(),
                "com.facebook.appmanager".into(),
                "com.facebook.system".into(),
                "com.amazon.appmanager".into(),
            ],
            include_auto_detected_games: true,
            is_custom: false,
        },
        Preset {
            id: "carhu_carplay_minimal".into(),
            name: "Car Head Unit Minimalist (Fokus CarPlay / AA / Maps)".into(),
            subtitle: "Head Unit Android 14 — Bersihkan App Kantor/HP Google Tak Dipakai di Mobil".into(),
            description: "Tambahan ringan untuk Head Unit 8GB/128GB yang fokus pada Apple CarPlay, Android Auto, GPS Offline, Radio FM, Bluetooth & hiburan mobil. Play Store, Play Services, Google Maps, dan seluruh fungsi mobil tetap 100% aman.".into(),
            target_brands: vec!["carhu".into()],
            packages: vec![
                "com.google.android.apps.docs".into(),
                "com.google.android.gm".into(),
                "com.google.android.apps.photos".into(),
                "com.google.android.calendar".into(),
                "com.google.android.keep".into(),
                "com.google.android.apps.youtube.music".into(),
                "com.google.android.apps.subscriptions.red".into(),
                "com.google.android.videos".into(),
                "com.google.android.feedback".into(),
                "com.android.printspooler".into(),
                "com.android.dreams.basic".into(),
                "com.android.dreams.phototable".into(),
            ],
            include_auto_detected_games: true,
            is_custom: false,
        },
        Preset {
            id: "stb_android_tv_safe".into(),
            name: "Android TV / STB Safe Clean (HG680-P / B860H / Mi Box)".into(),
            subtitle: "STB & TV Box — Hapus Bloat Operator, Screensaver & Stub Promo".into(),
            description: "Membersihkan bloatware bawaan STB Android TV (promo operator, Google Play Games/Movies/Books stub, Amazon/Netflix preinstall, screensaver berat & feedback) tanpa menyentuh TV Launcher, HDMI/Droidlogic, Settings, Wi-Fi/LAN, atau Play Store.".into(),
            target_brands: vec!["stb".into(), "all".into()],
            packages: vec![
                "com.google.android.videos".into(),
                "com.google.android.play.games".into(),
                "com.google.android.apps.books".into(),
                "com.google.android.apps.magazines".into(),
                "com.google.android.music".into(),
                "com.google.android.apps.youtube.music".into(),
                "com.google.android.feedback".into(),
                "com.google.android.marvin.talkback".into(),
                "com.android.dreams.basic".into(),
                "com.android.dreams.phototable".into(),
                "com.android.egg".into(),
                "com.android.printspooler".into(),
                "com.android.bips".into(),
                "com.android.wallpaper.livepicker".into(),
                "com.amazon.appmanager".into(),
                "com.netflix.partner.activation".into(),
                "com.facebook.services".into(),
                "com.facebook.appmanager".into(),
                "com.facebook.system".into(),
                "com.telkom.useetv".into(),
                "com.indihome.useetv".into(),
                "com.useetv.launcher.promo".into(),
            ],
            include_auto_detected_games: true,
            is_custom: false,
        },
        Preset {
            id: "stb_android_tv_ram_saver".into(),
            name: "Android TV / STB — Ultra-Light RAM Saver (1–2 GB RAM)".into(),
            subtitle: "STB RAM Kecil — Kurangi Layanan Background untuk Streaming Lancar".into(),
            description: "Preset hemat RAM khusus STB Android TV 1–2 GB RAM (HG680-P, B860H, X96 Mini, Mi Box) agar navigasi menu & streaming 1080p jauh lebih responsif tanpa perlu flash Linux.".into(),
            target_brands: vec!["stb".into()],
            packages: vec![
                "com.google.android.apps.wellbeing".into(),
                "com.google.android.apps.docs".into(),
                "com.google.android.apps.photos".into(),
                "com.google.android.calendar".into(),
                "com.google.android.keep".into(),
                "com.google.android.videos".into(),
                "com.google.android.play.games".into(),
                "com.google.android.feedback".into(),
                "com.android.printspooler".into(),
                "com.android.dreams.basic".into(),
                "com.android.dreams.phototable".into(),
                "com.android.wallpaper.livepicker".into(),
            ],
            include_auto_detected_games: true,
            is_custom: false,
        },
        Preset {
            id: "vivo_safe".into(),
            name: "Vivo / iQOO Funtouch OS Safe Clean".into(),
            subtitle: "Funtouch OS — V-Appstore, Game Center, Vivo Browser, Global Search".into(),
            description: "Cleans V-Appstore game promos and preinstalled OEM bloat on Vivo & iQOO devices.".into(),
            target_brands: vec!["vivo".into()],
            packages: vec![
                "com.vivo.appstore".into(),
                "com.vivo.game".into(),
                "com.vivo.browser".into(),
                "com.vivo.globalsearch".into(),
                "com.facebook.services".into(),
                "com.facebook.appmanager".into(),
                "com.facebook.system".into(),
            ],
            include_auto_detected_games: true,
            is_custom: false,
        },
    ]
}

pub fn resolve_preset_matches<'a>(
    preset: &Preset,
    installed: &'a [PackageEntry],
) -> Vec<&'a PackageEntry> {
    let mut matched = Vec::new();
    for entry in installed {
        if !entry.is_installed_u0 || entry.effective_safety().is_blocked() {
            continue;
        }
        let explicitly_listed = preset.packages.iter().any(|p| p == &entry.package_name);
        let auto_game = preset.include_auto_detected_games && entry.is_game_detected();

        if explicitly_listed || auto_game {
            matched.push(entry);
        }
    }
    matched
}

pub fn export_preset_to_dir(preset: &Preset, dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("Gagal membuat folder export preset: {e}"))?;
    let slug: String = preset
        .name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    let filename = format!("colke_preset_{slug}.json");
    let path = dir.join(filename);
    let wrapper = PresetExportFile {
        format: "colkeapp-preset-v1".into(),
        app: "ColkeApp".into(),
        exported_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        preset: preset.clone(),
    };
    let json = serde_json::to_string_pretty(&wrapper)
        .map_err(|e| format!("Gagal serialize preset: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Gagal menulis file preset: {e}"))?;
    Ok(path)
}

/// Imports either a `PresetExportFile` wrapper or a bare `Preset` JSON file.
/// Automatically strips any critical bootloop packages for safety.
pub fn import_preset_from_file(path: &Path) -> Result<Preset, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Gagal membaca file {}: {e}", path.display()))?;

    let mut preset: Preset = if let Ok(wrapped) = serde_json::from_str::<PresetExportFile>(&raw) {
        wrapped.preset
    } else {
        serde_json::from_str::<Preset>(&raw)
            .map_err(|e| format!("Format JSON preset tidak valid: {e}"))?
    };

    // Security sanitize: strip critical bootloop packages from any imported preset
    preset.packages.retain(|pkg| {
        !lookup_package_meta(pkg)
            .map(|m| m.safety.is_blocked())
            .unwrap_or(false)
    });
    preset.is_custom = true;
    preset.id = format!(
        "imported_{}_{}",
        preset
            .name
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(16)
            .collect::<String>(),
        Local::now().format("%H%M%S")
    );
    Ok(preset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critical_packages_are_always_blocked_even_with_uad() {
        let mut fake_uad = HashMap::new();
        fake_uad.insert(
            "com.miui.securitycenter".to_string(),
            KnownPackageMeta {
                package_name: "com.miui.securitycenter".into(),
                label: "Bad Override".into(),
                category: PackageCategory::OemBloat,
                safety: SafetyTier::Safe,
                description: "Attempted downgrade".into(),
                from_uad: true,
            },
        );
        let meta = lookup_package_meta_with_uad("com.miui.securitycenter", &fake_uad).unwrap();
        assert!(meta.safety.is_blocked());
        assert!(!meta.from_uad);
    }

    #[test]
    fn transsion_launchers_blocked_and_aha_games_safe() {
        assert!(
            lookup_package_meta("com.transsion.XOSLauncher")
                .unwrap()
                .safety
                .is_blocked()
        );
        assert_eq!(
            lookup_package_meta("com.transsion.aha.games")
                .unwrap()
                .safety,
            SafetyTier::Safe
        );
    }

    #[test]
    fn detects_getapps_and_palmstore_auto_installed_games() {
        assert!(
            detect_auto_game_or_bloat(
                "com.nebula.mahjongtile",
                false,
                false,
                Some("com.xiaomi.mipicks")
            )
            .is_some()
        );
        assert!(
            detect_auto_game_or_bloat(
                "com.some.casino.app",
                false,
                false,
                Some("com.transsion.sk")
            )
            .is_some()
        );
        assert!(
            detect_auto_game_or_bloat(
                "com.miui.weather2",
                false,
                false,
                Some("com.xiaomi.mipicks")
            )
            .is_none()
        );
    }

    #[test]
    fn preset_export_and_import_sanitizes_critical_packages() {
        let tmp_dir = std::env::temp_dir().join("colkeapp_test_presets");
        let unsafe_preset = Preset {
            id: "test".into(),
            name: "Community Test".into(),
            subtitle: "Sub".into(),
            description: "Desc".into(),
            target_brands: vec!["all".into()],
            packages: vec!["com.miui.securitycenter".into(), "com.xiaomi.glgm".into()],
            include_auto_detected_games: false,
            is_custom: true,
        };
        let exported = export_preset_to_dir(&unsafe_preset, &tmp_dir).unwrap();
        let imported = import_preset_from_file(&exported).unwrap();
        assert_eq!(imported.packages, vec!["com.xiaomi.glgm".to_string()]);
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn car_head_unit_critical_hardware_and_carplay_are_hard_protected() {
        for critical_pkg in [
            "com.zjinnova.zlink",
            "com.zjinnova.zlink5",
            "com.carlink.carlink",
            "com.tlink.tlink",
            "com.suding.speedplay",
            "com.google.android.projection.gearhead",
            "com.syu.ms",
            "com.syu.radio",
            "com.syu.bt",
            "com.syu.canbus",
            "com.syu.videoout",
            "com.ts.MainUI",
            "com.pioneer.swc",
            "com.pioneer.dsp",
            "com.hiworld.canbus.honda",
            "com.google.android.apps.maps",
            "com.android.bluetooth",
        ] {
            let meta = lookup_package_meta(critical_pkg)
                .unwrap_or_else(|| panic!("expected critical guard for {critical_pkg}"));
            assert!(
                meta.safety.is_blocked(),
                "{critical_pkg} must be Critical-blocked on Car Head Units"
            );
        }

        // Safe Chinese HU bloat must remain removable
        assert_eq!(
            lookup_package_meta("com.tencent.android.qqdownloader")
                .unwrap()
                .safety,
            SafetyTier::Recommended
        );
        assert_eq!(
            lookup_package_meta("com.autonavi.amapauto").unwrap().safety,
            SafetyTier::Safe
        );
    }

    #[test]
    fn device_admin_knox_payjoy_and_stb_core_are_hard_protected() {
        for critical_pkg in [
            "com.payjoy.access",
            "com.samsung.android.fmm",
            "com.sec.enterprise.knox.cloudmdm.smdms",
            "com.samsung.android.kgclient",
            "com.google.android.tvlauncher",
            "com.android.tv.settings",
            "com.droidlogic.overlay",
        ] {
            let meta = lookup_package_meta(critical_pkg)
                .unwrap_or_else(|| panic!("expected critical guard for {critical_pkg}"));
            assert!(
                meta.safety.is_blocked(),
                "{critical_pkg} must be Critical-blocked"
            );
        }
        assert!(
            builtin_presets()
                .iter()
                .any(|p| p.id == "stb_android_tv_safe")
        );
    }
}
