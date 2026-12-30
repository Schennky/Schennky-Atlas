use crate::cleanup::Storage;
use crate::windows::{run, system_program};
use serde::de::DeserializeOwned;
use serde::Deserialize;

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

#[derive(Deserialize, Default, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Facts {
    pub errors: Vec<String>,
    pub is_admin: bool,
    pub os: Option<Os>,
    pub system_drive: Option<String>,
    pub ram_total: u64,
    pub pagefile_auto: Option<bool>,
    pub laptop: bool,
    pub cpus: Vec<Cpu>,
    pub memory: Vec<Memory>,
    pub gpus: Vec<Gpu>,
    pub volumes: Vec<Volume>,
    pub disks: Vec<Disk>,
    pub system_disk: Option<String>,
    pub pending_reboot: Option<bool>,
    pub vbs_running: Option<bool>,
    pub hvci_running: Option<bool>,
    pub bios: Option<Bios>,
    pub device_errors: Vec<DeviceError>,
    pub user_sid: Option<String>,
    #[serde(skip)]
    pub security: Security,
    #[serde(skip)]
    pub diag: Diag,
    #[serde(skip)]
    pub net: Net,
    #[serde(skip)]
    pub storage: Storage,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct Os {
    pub caption: String,
    pub version: String,
    pub build: u32,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Cpu {
    pub name: String,
    pub cores: u32,
    pub threads: u32,
    pub max_clock: u32,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct Memory {
    pub capacity: u64,
    pub speed: u32,
    pub configured: u32,
    pub kind: u32,
    pub slot: String,
    pub bank: String,
    pub part: String,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Gpu {
    pub name: String,
    pub driver_version: String,
    pub driver_age_days: Option<i64>,
    pub current_refresh: u32,
    pub max_refresh: u32,
    pub width: u32,
    pub height: u32,
    pub link_width: Option<u32>,
    pub max_link_width: Option<u32>,
    pub link_gen: Option<u32>,
    pub max_link_gen: Option<u32>,
}

impl Gpu {
    pub fn is_virtual(&self) -> bool {
        let n = self.name.to_lowercase();
        n.contains("microsoft basic") || n.contains("remote") || n.contains("virtual") || n.contains("parsec")
    }

    /// Integrated graphics share system RAM and are driven by the motherboard outputs.
    pub fn is_integrated(&self) -> bool {
        let n = self.name.to_lowercase();
        ["uhd graphics", "iris", "hd graphics", "radeon(tm) graphics", "radeon graphics", "radeon(tm) vega", "radeon vega"]
            .iter()
            .any(|k| n.contains(k))
            || (n.contains("intel") && n.contains("graphics") && !n.contains("arc"))
    }

    pub fn drives_display(&self) -> bool {
        self.width > 0 && self.height > 0
    }
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct Volume {
    pub id: String,
    pub free: u64,
    pub size: u64,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct Disk {
    pub number: String,
    pub name: String,
    pub media: String,
    pub bus: String,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Bios {
    pub version: String,
    pub vendor: String,
    pub age_days: Option<i64>,
    pub board: String,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct DeviceError {
    pub name: String,
    pub code: u32,
    pub class: String,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Security {
    pub errors: Vec<String>,
    pub antivirus: Vec<Antivirus>,
    pub defender: Option<Defender>,
    pub firewall: Vec<FirewallProfile>,
    /// Shell property System.Volume.BitLockerProtection: 1 on, 2 off, 3 in progress.
    pub bitlocker: Option<u32>,
    pub tpm: Option<Tpm>,
    pub last_update_days: Option<i64>,
    pub admin_member: Option<bool>,
    pub guest_enabled: Option<bool>,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Antivirus {
    pub name: String,
    pub enabled: bool,
    pub up_to_date: bool,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Defender {
    pub running: bool,
    pub mode: String,
    pub real_time: bool,
    pub signature_age_days: i64,
    pub tamper_protected: bool,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct FirewallProfile {
    pub name: String,
    pub enabled: bool,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct Tpm {
    pub present: bool,
    pub enabled: Option<bool>,
    pub version: String,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Diag {
    pub errors: Vec<String>,
    pub uptime_hours: Option<u64>,
    pub memory_total_kb: u64,
    pub memory_free_kb: u64,
    pub commit_total_kb: u64,
    pub commit_free_kb: u64,
    pub bugchecks: Events,
    pub unexpected_shutdowns: Events,
    pub whea: Events,
    pub gpu_resets: Events,
    pub disk_errors: Events,
    pub app_crashes: Vec<Counted>,
    pub top_memory: Vec<Usage>,
    pub top_cpu: Vec<Usage>,
    pub cpu_load: Option<u32>,
    pub disk_health: Vec<DiskHealth>,
    pub thermal_zones: Vec<i64>,
    pub minidumps: Option<u32>,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Events {
    pub count: u32,
    pub last_days_ago: Option<i64>,
    pub details: Vec<String>,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct Counted {
    pub name: String,
    pub count: u32,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct Usage {
    pub name: String,
    pub value: u64,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct DiskHealth {
    pub name: String,
    pub health: String,
    pub status: String,
    pub temperature: Option<i64>,
    pub wear: Option<i64>,
    pub read_errors: Option<i64>,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Net {
    pub errors: Vec<String>,
    pub gateway: Option<String>,
    pub active_index: Option<u32>,
    pub adapters: Vec<Adapter>,
    pub vpn: Vec<String>,
    pub wifi: Option<Wifi>,
    pub pings: Vec<Probe>,
    pub dns_times: Vec<Probe>,
}

#[derive(Deserialize, Default, Debug, Clone)]
#[serde(default, rename_all = "camelCase")]
pub struct Adapter {
    pub index: u32,
    pub guid: String,
    pub name: String,
    pub description: String,
    pub wifi: bool,
    pub link_mbps: u64,
    pub dns: Vec<String>,
    pub static_dns: Vec<String>,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Wifi {
    pub ssid: String,
    pub signal: u32,
    pub channel: u32,
    pub radio: String,
    pub band: String,
    pub rx_mbps: u32,
}

#[derive(Deserialize, Default, Debug)]
#[serde(default)]
pub struct Probe {
    pub label: String,
    pub host: String,
    /// Milliseconds, -1 when the request failed.
    pub samples: Vec<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProbeStats {
    pub median: f64,
    pub average: f64,
    pub jitter: f64,
    pub loss: f64,
}

impl Probe {
    pub fn stats(&self) -> Option<ProbeStats> {
        let ok: Vec<f64> = self.samples.iter().filter(|s| **s >= 0).map(|s| *s as f64).collect();
        if self.samples.is_empty() {
            return None;
        }
        let loss = 100.0 * (self.samples.len() - ok.len()) as f64 / self.samples.len() as f64;
        if ok.is_empty() {
            return Some(ProbeStats { median: f64::NAN, average: f64::NAN, jitter: f64::NAN, loss });
        }
        let mut sorted = ok.clone();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2];
        let average = ok.iter().sum::<f64>() / ok.len() as f64;
        let jitter = if ok.len() > 1 {
            ok.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>() / (ok.len() - 1) as f64
        } else {
            0.0
        };
        Some(ProbeStats { median, average, jitter, loss })
    }
}

impl Net {
    pub fn active(&self) -> Option<&Adapter> {
        let index = self.active_index?;
        self.adapters.iter().find(|a| a.index == index)
    }
}

impl Facts {
    pub fn build(&self) -> u32 {
        self.os.as_ref().map_or(0, |os| os.build)
    }

    pub fn system_disk(&self) -> Option<&Disk> {
        let number = self.system_disk.as_ref()?;
        self.disks.iter().find(|d| &d.number == number)
    }

    pub fn has_ssd(&self) -> bool {
        self.disks.iter().any(|d| d.media == "SSD")
    }

    pub fn all_errors(&self) -> Vec<&String> {
        self.errors
            .iter()
            .chain(&self.security.errors)
            .chain(&self.diag.errors)
            .chain(&self.net.errors)
            .collect()
    }

    pub fn inventory(&self) -> Vec<(&'static str, Vec<String>)> {
        let mut out = Vec::new();
        if let Some(os) = &self.os {
            out.push((
                "Windows",
                vec![format!("{} — version {} (build {})", os.caption, os.version, os.build)],
            ));
        }
        if let Some(bios) = &self.bios {
            out.push((
                "Carte mère",
                vec![format!(
                    "{} — BIOS {} ({}){}",
                    bios.board,
                    bios.version,
                    bios.vendor,
                    bios.age_days.map_or(String::new(), |d| format!(", publié il y a {d} jours"))
                )],
            ));
        }
        let mut cpu: Vec<String> = self
            .cpus
            .iter()
            .map(|c| format!("{} : {} cœurs / {} threads, {} MHz max", c.name, c.cores, c.threads, c.max_clock))
            .collect();
        cpu.push(format!("RAM totale : {:.1} Gio", self.ram_total as f64 / GIB));
        for m in &self.memory {
            cpu.push(format!(
                "{} {} : {:.0} Gio {} {}, {} MT/s configurés (SPD {} MT/s)",
                m.slot,
                m.bank,
                m.capacity as f64 / GIB,
                memory_kind(m.kind),
                m.part,
                m.configured,
                m.speed
            ));
        }
        out.push(("CPU et mémoire", cpu));
        out.push((
            "GPU et affichage",
            self.gpus
                .iter()
                .map(|g| {
                    let mut line = format!(
                        "{} — pilote {}{}",
                        g.name,
                        g.driver_version,
                        g.driver_age_days.map_or(String::new(), |d| format!(" ({d} jours)"))
                    );
                    if g.drives_display() {
                        line += &format!(" — {}×{} à {} Hz", g.width, g.height, g.current_refresh);
                    }
                    if let (Some(w), Some(gen)) = (g.link_width, g.link_gen) {
                        line += &format!(" — PCIe {gen}.0 x{w}");
                    }
                    line
                })
                .collect(),
        ));
        let mut storage: Vec<String> = self
            .disks
            .iter()
            .map(|d| format!("Disque {} : {} — {} ({})", d.number, d.name, d.media, d.bus))
            .collect();
        storage.extend(self.volumes.iter().map(|v| {
            format!(
                "{} : {:.1} / {:.1} Gio libres ({:.0} %)",
                v.id,
                v.free as f64 / GIB,
                v.size as f64 / GIB,
                v.free as f64 * 100.0 / v.size.max(1) as f64
            )
        }));
        out.push(("Stockage", storage));
        let net: Vec<String> = self
            .net
            .adapters
            .iter()
            .map(|a| {
                format!(
                    "{} ({}) : {} Mbit/s, DNS {}",
                    a.name,
                    a.description,
                    a.link_mbps,
                    if a.dns.is_empty() { "—".into() } else { a.dns.join(", ") }
                )
            })
            .collect();
        if !net.is_empty() {
            out.push(("Réseau", net));
        }
        let flag = |v: Option<bool>| match v {
            Some(true) => "oui",
            Some(false) => "non",
            None => "inconnu",
        };
        out.push((
            "État du système",
            vec![
                format!("Droits administrateur : {}", flag(Some(self.is_admin))),
                format!("Redémarrage en attente : {}", flag(self.pending_reboot)),
                format!("Fichier d’échange géré par Windows : {}", flag(self.pagefile_auto)),
                format!("VBS active : {}", flag(self.vbs_running)),
                format!("Intégrité de la mémoire (HVCI) active : {}", flag(self.hvci_running)),
                format!("Ordinateur portable : {}", flag(Some(self.laptop))),
                format!(
                    "Démarré depuis : {}",
                    self.diag.uptime_hours.map_or("inconnu".into(), |h| format!("{} j {} h", h / 24, h % 24))
                ),
            ],
        ));
        out
    }
}

pub fn memory_kind(kind: u32) -> &'static str {
    match kind {
        26 => "DDR4",
        34 => "DDR5",
        24 => "DDR3",
        _ => "type inconnu",
    }
}

pub fn gib(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.1} Gio", b / GIB)
    } else {
        format!("{:.0} Mio", b / 1024.0 / 1024.0)
    }
}

pub fn parse(json: &[u8]) -> Result<Facts, String> {
    parse_as(json)
}

fn parse_as<T: DeserializeOwned>(json: &[u8]) -> Result<T, String> {
    serde_json::from_slice(json).map_err(|err| format!("Résultat du scan illisible : {err}"))
}

fn powershell(script: &'static str) -> Result<Vec<u8>, String> {
    let executable = system_program(r"WindowsPowerShell\v1.0\powershell.exe")?;
    run(
        &executable,
        &[
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ],
    )
}

fn collect<T: DeserializeOwned + Default + Send + 'static>(
    name: &'static str,
    script: &'static str,
) -> std::thread::JoinHandle<(T, Option<String>)> {
    std::thread::spawn(move || match powershell(script).and_then(|json| parse_as(&json)) {
        Ok(value) => (value, None),
        Err(err) => (T::default(), Some(format!("{name} : {err}"))),
    })
}

fn join<T: Default>(handle: std::thread::JoinHandle<(T, Option<String>)>, errors: &mut Vec<String>) -> T {
    match handle.join() {
        Ok((value, error)) => {
            errors.extend(error);
            value
        }
        Err(_) => {
            errors.push("Une collecte s’est interrompue.".into());
            T::default()
        }
    }
}

/// Read-only collection; the scripts run in parallel. Only the network part sends traffic
/// (a few pings and DNS lookups) to measure latency.
pub fn scan() -> Result<Facts, String> {
    let security = collect::<Security>("Sécurité", include_str!("security.ps1"));
    let diag = collect::<Diag>("Diagnostic", include_str!("diagnostics.ps1"));
    let net = collect::<Net>("Réseau", include_str!("network.ps1"));
    let system = parse(&powershell(include_str!("system.ps1"))?);
    let mut errors = Vec::new();
    let security = join(security, &mut errors);
    let diag = join(diag, &mut errors);
    let net = join(net, &mut errors);
    let mut facts = system?;
    facts.errors.extend(errors);
    facts.security = security;
    facts.diag = diag;
    facts.net = net;
    facts.storage = crate::cleanup::measure(&facts);
    Ok(facts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_partial_results_with_single_items() {
        let facts = parse(
            br#"{"errors":["Disques : refus"],"isAdmin":false,"os":{"caption":"Windows 11","version":"10.0.26100","build":26100},
            "gpus":[{"name":"GPU","driverVersion":"1","driverAgeDays":null,"currentRefresh":60,"maxRefresh":144,"linkWidth":null}]}"#,
        )
        .unwrap();
        assert_eq!(facts.build(), 26100);
        assert_eq!(facts.gpus[0].max_refresh, 144);
        assert!(facts.disks.is_empty() && facts.pending_reboot.is_none());
    }

    #[test]
    fn probe_statistics_ignore_lost_packets() {
        let probe = Probe { label: "x".into(), host: "x".into(), samples: vec![10, 20, -1, 10] };
        let s = probe.stats().unwrap();
        assert_eq!((s.median, s.loss), (10.0, 25.0));
        assert!((s.jitter - 10.0).abs() < 1e-9);
    }

    #[test]
    fn recognises_integrated_gpus() {
        let gpu = |name: &str| Gpu { name: name.into(), ..Default::default() };
        assert!(gpu("AMD Radeon(TM) Graphics").is_integrated());
        assert!(gpu("Intel(R) UHD Graphics 770").is_integrated());
        assert!(!gpu("AMD Radeon RX 7900 XTX").is_integrated());
        assert!(!gpu("Intel(R) Arc(TM) A770 Graphics").is_integrated());
    }

    #[test]
    #[ignore = "interroge le PC Windows réel, en lecture seule"]
    fn scans_live_system() {
        let facts = scan().unwrap();
        assert!(facts.os.is_some(), "{:?}", facts.all_errors());
        println!("{facts:#?}");
    }
}
