//! On-demand network measurements: multi-server speed test and DNS resolver benchmark.
//! Nothing here changes the system; results only feed the network module.

use crate::modules::network::{provider_of, PROVIDERS};
use std::io::Read;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Status line shown in the UI while a measurement runs.
pub type Progress = Arc<Mutex<String>>;

fn report(progress: &Progress, text: String) {
    if let Ok(mut p) = progress.lock() {
        *p = text;
    }
}

const STOPPED: &str = "Mesure arrêtée.";

pub struct SpeedServer {
    pub name: &'static str,
    pub location: &'static str,
    pub host: &'static str,
    pub download: &'static str,
    pub upload: Option<&'static str>,
}

pub const SPEED_SERVERS: [SpeedServer; 5] = [
    SpeedServer {
        name: "Cloudflare",
        location: "serveur le plus proche",
        host: "speed.cloudflare.com",
        download: "https://speed.cloudflare.com/__down?bytes=50000000",
        upload: Some("https://speed.cloudflare.com/__up"),
    },
    SpeedServer {
        name: "Scaleway",
        location: "Paris",
        host: "scaleway.testdebit.info",
        download: "https://scaleway.testdebit.info/100M.iso",
        upload: Some("https://scaleway.testdebit.info/"),
    },
    SpeedServer {
        name: "OVHcloud",
        location: "Roubaix",
        host: "proof.ovh.net",
        download: "https://proof.ovh.net/files/100Mb.dat",
        upload: None,
    },
    SpeedServer {
        name: "Hetzner",
        location: "Nuremberg",
        host: "nbg1-speed.hetzner.com",
        download: "https://nbg1-speed.hetzner.com/100MB.bin",
        upload: None,
    },
    SpeedServer {
        name: "Hetzner",
        location: "Helsinki",
        host: "hel1-speed.hetzner.com",
        download: "https://hel1-speed.hetzner.com/100MB.bin",
        upload: None,
    },
];

const STREAMS: usize = 4;
const WARMUP: Duration = Duration::from_millis(1500);
const PHASE: Duration = Duration::from_secs(6);
/// Upper bound of one upload request; streams post again until the phase ends.
const UPLOAD_REQUEST: u64 = 50_000_000;

#[derive(Clone, Debug)]
pub struct SpeedRow {
    pub name: &'static str,
    pub location: &'static str,
    /// Median TCP connection time in ms.
    pub latency: Option<f64>,
    /// Mbit/s.
    pub download: Result<f64, String>,
    /// Mbit/s, `None` when the server does not accept uploads.
    pub upload: Option<Result<f64, String>>,
}

#[derive(Clone, Debug, Default)]
pub struct SpeedReport {
    pub rows: Vec<SpeedRow>,
}

fn mean(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, n) = values.fold((0.0, 0usize), |(s, n), v| (s + v, n + 1));
    (n > 0).then(|| sum / n as f64)
}

impl SpeedReport {
    pub fn latency(&self) -> Option<f64> {
        mean(self.rows.iter().filter_map(|r| r.latency))
    }

    pub fn download(&self) -> Option<f64> {
        mean(self.rows.iter().filter_map(|r| r.download.as_ref().ok().copied()))
    }

    pub fn upload(&self) -> Option<f64> {
        mean(self.rows.iter().filter_map(|r| r.upload.as_ref()?.as_ref().ok().copied()))
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                // Use the Windows certificate store (Schannel) instead of bundled WebPKI roots.
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_per_read(Some(Duration::from_secs(5)))
        .timeout_per_write(Some(Duration::from_secs(5)))
        .timeout_global(Some(PHASE + Duration::from_secs(10)))
        .build()
        .into()
}

fn tcp_latency(host: &str, cancel: &AtomicBool) -> Option<f64> {
    let addr = (host, 443).to_socket_addrs().ok()?.next()?;
    let mut samples: Vec<f64> = (0..5)
        .take_while(|_| !cancel.load(Ordering::Relaxed))
        .filter_map(|_| {
            let start = Instant::now();
            let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).ok()?;
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            drop(stream);
            Some(ms)
        })
        .collect();
    samples.sort_by(f64::total_cmp);
    samples.get(samples.len() / 2).copied()
}

/// Runs `STREAMS` parallel transfers for `PHASE` and returns the steady-state rate in Mbit/s.
fn measure(cancel: &AtomicBool, stream: impl Fn(&AtomicU64, Instant) -> Result<(), String> + Sync) -> Result<f64, String> {
    let bytes = AtomicU64::new(0);
    let start = Instant::now();
    let deadline = start + PHASE;
    let (errors, (delta, secs)): (Vec<String>, (u64, f64)) = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..STREAMS).map(|_| scope.spawn(|| stream(&bytes, deadline))).collect();
        let wait = |until: Instant| {
            while Instant::now() < until && !cancel.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        wait(start + WARMUP);
        let (b0, t0) = (bytes.load(Ordering::Relaxed), Instant::now());
        wait(deadline);
        // Sampled before joining so that the in-flight tail after the deadline is not counted.
        let measured = (bytes.load(Ordering::Relaxed) - b0, t0.elapsed().as_secs_f64());
        let errors = workers.into_iter().filter_map(|w| w.join().ok().and_then(Result::err)).collect();
        (errors, measured)
    });
    if cancel.load(Ordering::Relaxed) {
        return Err(STOPPED.into());
    }
    if delta == 0 || secs <= 0.0 {
        return Err(errors.into_iter().next().unwrap_or_else(|| "aucune donnée transférée".into()));
    }
    Ok(delta as f64 * 8.0 / secs / 1_000_000.0)
}

fn download_stream(url: &str, bytes: &AtomicU64, deadline: Instant, cancel: &AtomicBool) -> Result<(), String> {
    let agent = agent();
    let mut buf = vec![0u8; 64 * 1024];
    while Instant::now() < deadline && !cancel.load(Ordering::Relaxed) {
        let mut response = agent.get(url).call().map_err(|e| e.to_string())?;
        let mut reader = response.body_mut().with_config().limit(u64::MAX).reader();
        loop {
            if Instant::now() >= deadline || cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    bytes.fetch_add(n as u64, Ordering::Relaxed);
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }
    Ok(())
}

/// Zero-filled request body that counts what is handed to the connection and ends at the deadline.
struct UploadBody<'a> {
    bytes: &'a AtomicU64,
    deadline: Instant,
    cancel: &'a AtomicBool,
    left: u64,
}

impl Read for UploadBody<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.left == 0 || Instant::now() >= self.deadline || self.cancel.load(Ordering::Relaxed) {
            return Ok(0);
        }
        let n = buf.len().min(self.left as usize).min(64 * 1024);
        buf[..n].fill(0);
        self.left -= n as u64;
        self.bytes.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

fn upload_stream(url: &str, bytes: &AtomicU64, deadline: Instant, cancel: &AtomicBool) -> Result<(), String> {
    let agent = agent();
    while Instant::now() < deadline && !cancel.load(Ordering::Relaxed) {
        let mut body = UploadBody { bytes, deadline, cancel, left: UPLOAD_REQUEST };
        let result = agent
            .post(url)
            .header("Content-Type", "application/octet-stream")
            .send(ureq::SendBody::from_reader(&mut body));
        // Ending the body at the deadline may make the server reply with an error: only failures
        // before the deadline count.
        if let Err(e) = result {
            if Instant::now() < deadline && !cancel.load(Ordering::Relaxed) {
                return Err(e.to_string());
            }
        }
    }
    Ok(())
}

pub fn speedtest(progress: &Progress, cancel: &AtomicBool) -> Result<SpeedReport, String> {
    let mut report_rows = Vec::new();
    let steps = SPEED_SERVERS.len() + SPEED_SERVERS.iter().filter(|s| s.upload.is_some()).count();
    let mut step = 0;
    for server in &SPEED_SERVERS {
        step += 1;
        let label = format!("{} ({})", server.name, server.location);
        report(progress, format!("Speedtest {step}/{steps} — débit descendant, {label}"));
        let latency = tcp_latency(server.host, cancel);
        let download = measure(cancel, |bytes, deadline| download_stream(server.download, bytes, deadline, cancel));
        let upload = server.upload.map(|url| {
            step += 1;
            report(progress, format!("Speedtest {step}/{steps} — débit montant, {label}"));
            measure(cancel, |bytes, deadline| upload_stream(url, bytes, deadline, cancel))
        });
        if cancel.load(Ordering::Relaxed) {
            return Err(STOPPED.into());
        }
        report_rows.push(SpeedRow { name: server.name, location: server.location, latency, download, upload });
    }
    let report = SpeedReport { rows: report_rows };
    if report.download().is_none() {
        let reason = report.rows.iter().find_map(|r| r.download.as_ref().err().cloned()).unwrap_or_default();
        return Err(format!("Aucun serveur de test n’a répondu : {reason}"));
    }
    Ok(report)
}

// ---------------------------------------------------------------------------------------------
// DNS benchmark

const DOMAINS: [&str; 12] = [
    "www.google.com",
    "www.youtube.com",
    "www.facebook.com",
    "www.wikipedia.org",
    "www.amazon.fr",
    "www.microsoft.com",
    "www.apple.com",
    "www.netflix.com",
    "www.twitch.tv",
    "discord.com",
    "store.steampowered.com",
    "www.reddit.com",
];
const ROUNDS: usize = 2;
const DNS_TIMEOUT: Duration = Duration::from_millis(1500);
/// Above this failure rate a resolver is never proposed.
pub const MAX_FAILURE_RATE: f64 = 0.10;

#[derive(Clone, Debug, PartialEq)]
pub struct DnsRow {
    /// Provider name, or `None` for a resolver outside the known list (box, ISP…).
    pub provider: Option<&'static str>,
    pub ip: String,
    /// Currently configured on the active adapter.
    pub current: bool,
    /// Median response time in ms of the successful queries.
    pub median: Option<f64>,
    pub failures: usize,
    pub total: usize,
}

impl DnsRow {
    pub fn failure_rate(&self) -> f64 {
        if self.total == 0 {
            1.0
        } else {
            self.failures as f64 / self.total as f64
        }
    }

    pub fn eligible(&self) -> bool {
        self.provider.is_some() && self.median.is_some() && self.failure_rate() <= MAX_FAILURE_RATE
    }
}

#[derive(Clone, Debug, Default)]
pub struct DnsReport {
    /// Fastest first; unreliable resolvers last.
    pub rows: Vec<DnsRow>,
}

impl DnsReport {
    /// Fastest eligible resolver, then the fastest eligible one from another provider.
    pub fn pick(&self) -> Option<(&DnsRow, &DnsRow)> {
        let mut eligible = self.rows.iter().filter(|r| r.eligible());
        let primary = eligible.next()?;
        let secondary = eligible.find(|r| r.provider != primary.provider)?;
        Some((primary, secondary))
    }
}

fn sort_rows(rows: &mut [DnsRow]) {
    rows.sort_by(|a, b| {
        (!a.eligible(), a.median.unwrap_or(f64::INFINITY))
            .partial_cmp(&(!b.eligible(), b.median.unwrap_or(f64::INFINITY)))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

fn dns_query(id: u16, name: &str) -> Vec<u8> {
    let mut q = Vec::with_capacity(32 + name.len());
    q.extend_from_slice(&id.to_be_bytes());
    q.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]); // recursion desired, 1 question
    for label in name.split('.') {
        q.push(label.len() as u8);
        q.extend_from_slice(label.as_bytes());
    }
    q.extend_from_slice(&[0, 0, 1, 0, 1]); // root, type A, class IN
    q
}

/// Response time in ms, or `None` on timeout, error or SERVFAIL/REFUSED.
fn resolve(server: SocketAddr, id: u16, name: &str) -> Option<f64> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.set_read_timeout(Some(DNS_TIMEOUT)).ok()?;
    socket.connect(server).ok()?;
    let query = dns_query(id, name);
    let start = Instant::now();
    socket.send(&query).ok()?;
    let mut buf = [0u8; 1500];
    while start.elapsed() < DNS_TIMEOUT {
        let n = socket.recv(&mut buf).ok()?;
        if n < 12 || buf[..2] != id.to_be_bytes() || buf[2] & 0x80 == 0 {
            continue;
        }
        let rcode = buf[3] & 0x0F;
        return matches!(rcode, 0 | 3).then(|| start.elapsed().as_secs_f64() * 1000.0);
    }
    None
}

pub fn dns_benchmark(current: &[String], progress: &Progress, cancel: &AtomicBool) -> Result<DnsReport, String> {
    let mut servers: Vec<(Option<&'static str>, String)> = PROVIDERS
        .iter()
        .flat_map(|(name, ips)| ips.iter().map(move |ip| (Some(*name), ip.to_string())))
        .collect();
    for ip in current {
        if ip.parse::<std::net::Ipv4Addr>().is_ok() && !servers.iter().any(|(_, s)| s == ip) {
            servers.push((provider_of(ip), ip.clone()));
        }
    }
    let addrs: Vec<SocketAddr> = servers
        .iter()
        .map(|(_, ip)| format!("{ip}:53").parse().map_err(|e| format!("{ip} : {e}")))
        .collect::<Result<_, _>>()?;
    let mut samples: Vec<Vec<Option<f64>>> = vec![Vec::new(); servers.len()];
    let mut id: u16 = (std::process::id() as u16) ^ 0x5A5A;
    let total = (ROUNDS + 1) * DOMAINS.len();
    let mut step = 0;
    // Round 0 warms each resolver's cache and is not counted; servers are interleaved so that a
    // temporary slowdown of the connection affects all of them equally.
    for round in 0..=ROUNDS {
        for domain in DOMAINS {
            step += 1;
            if cancel.load(Ordering::Relaxed) {
                return Err(STOPPED.into());
            }
            report(progress, format!("Benchmark DNS — requête {step}/{total} sur {} serveurs", servers.len()));
            for (i, addr) in addrs.iter().enumerate() {
                id = id.wrapping_add(1);
                let result = resolve(*addr, id, domain);
                if round > 0 {
                    samples[i].push(result);
                }
            }
        }
    }
    let mut rows: Vec<DnsRow> = servers
        .into_iter()
        .zip(samples)
        .map(|((provider, ip), s)| {
            let mut ok: Vec<f64> = s.iter().flatten().copied().collect();
            ok.sort_by(f64::total_cmp);
            DnsRow {
                provider,
                current: current.contains(&ip),
                ip,
                median: ok.get(ok.len() / 2).copied(),
                failures: s.len() - ok.len(),
                total: s.len(),
            }
        })
        .collect();
    sort_rows(&mut rows);
    if rows.iter().all(|r| r.median.is_none()) {
        return Err("Aucun serveur DNS n’a répondu : la connexion ou le pare-feu bloque peut-être le port UDP 53.".into());
    }
    Ok(DnsReport { rows })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(provider: &'static str, ip: &str, median: f64, failures: usize) -> DnsRow {
        DnsRow { provider: Some(provider), ip: ip.into(), current: false, median: Some(median), failures, total: 24 }
    }

    #[test]
    fn primary_and_secondary_never_share_a_provider() {
        let mut rows = vec![
            row("Cloudflare", "1.1.1.1", 9.0, 0),
            row("Cloudflare", "1.0.0.1", 10.0, 0),
            row("Google", "8.8.8.8", 30.0, 12),
            row("Quad9", "9.9.9.9", 14.0, 0),
            DnsRow { provider: None, ip: "192.168.1.1".into(), current: true, median: Some(2.0), failures: 0, total: 24 },
        ];
        sort_rows(&mut rows);
        let report = DnsReport { rows };
        let (primary, secondary) = report.pick().unwrap();
        assert_eq!((primary.ip.as_str(), secondary.ip.as_str()), ("1.1.1.1", "9.9.9.9"));
        assert_eq!(report.rows.last().unwrap().ip, "8.8.8.8");
    }

    #[test]
    fn no_pair_when_only_one_provider_is_reliable() {
        let report = DnsReport { rows: vec![row("Cloudflare", "1.1.1.1", 9.0, 0), row("Cloudflare", "1.0.0.1", 10.0, 0), row("Google", "8.8.8.8", 12.0, 10)] };
        assert!(report.pick().is_none());
    }

    #[test]
    fn dns_query_is_well_formed() {
        let q = dns_query(0x1234, "discord.com");
        assert_eq!(&q[..4], &[0x12, 0x34, 0x01, 0x00]);
        assert_eq!(&q[12..], b"\x07discord\x03com\x00\x00\x01\x00\x01");
    }

    #[test]
    fn averages_ignore_failed_servers() {
        let ok = |d: f64, u: Option<f64>| SpeedRow { name: "x", location: "y", latency: Some(10.0), download: Ok(d), upload: u.map(Ok) };
        let mut failed = ok(0.0, None);
        failed.download = Err("timeout".into());
        failed.latency = None;
        let report = SpeedReport { rows: vec![ok(300.0, Some(40.0)), ok(100.0, None), failed] };
        assert_eq!(report.download(), Some(200.0));
        assert_eq!(report.upload(), Some(40.0));
        assert_eq!(report.latency(), Some(10.0));
    }

    #[test]
    #[ignore = "mesure réelle : télécharge plusieurs centaines de Mo"]
    fn live_speedtest_and_dns_benchmark() {
        let progress = Progress::default();
        let cancel = AtomicBool::new(false);
        let dns = dns_benchmark(&[], &progress, &cancel).unwrap();
        for r in &dns.rows {
            println!("{:?} {} {:?} ms, {}/{} échecs", r.provider, r.ip, r.median, r.failures, r.total);
        }
        println!("Choix : {:?}", dns.pick().map(|(a, b)| (&a.ip, &b.ip)));
        let speed = speedtest(&progress, &cancel).unwrap();
        for r in &speed.rows {
            println!("{} ({}) : {:?} ms, ↓ {:?}, ↑ {:?}", r.name, r.location, r.latency, r.download, r.upload);
        }
        println!("Moyenne : {:?} ms, ↓ {:?} Mbit/s, ↑ {:?} Mbit/s", speed.latency(), speed.download(), speed.upload());
    }
}
