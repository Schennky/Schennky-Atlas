use crate::checks::{Action, Check, DnsChange, Level, Module, Status};
use crate::facts::{Adapter, Facts, Probe, ProbeStats};
use crate::nettest::{DnsReport, DnsRow, MAX_FAILURE_RATE};
use crate::registry::{Hive, RegRead, Val};

const M: Module = Module::Network;
const LINK: &str = "Connexion";
const QUALITY: &str = "Qualité de la liaison";
const DNS: &str = "Serveurs DNS";
/// Probe labels written by network.ps1.
const GATEWAY: &str = "Box / routeur";
const CURRENT: &str = "DNS actuel";

/// Public resolvers: provider name, then its primary and secondary IPv4 addresses.
pub const PROVIDERS: [(&str, [&str; 2]); 7] = [
    ("Cloudflare", ["1.1.1.1", "1.0.0.1"]),
    ("Google", ["8.8.8.8", "8.8.4.4"]),
    ("Quad9", ["9.9.9.9", "149.112.112.112"]),
    ("OpenDNS", ["208.67.222.222", "208.67.220.220"]),
    ("AdGuard (non filtrant)", ["94.140.14.140", "94.140.14.141"]),
    ("Control D (non filtrant)", ["76.76.2.0", "76.76.10.0"]),
    ("DNS.SB", ["185.222.222.222", "45.11.45.11"]),
];

pub fn provider_of(ip: &str) -> Option<&'static str> {
    PROVIDERS.iter().find(|(_, ips)| ips.contains(&ip)).map(|(name, _)| *name)
}

fn ms(v: f64) -> String {
    if v.is_nan() {
        "—".into()
    } else {
        format!("{v:.0} ms")
    }
}

fn describe(stats: &ProbeStats) -> String {
    format!("médiane {}, gigue {}, pertes {:.0} %", ms(stats.median), ms(stats.jitter), stats.loss)
}

fn link(facts: &Facts) -> Vec<Check> {
    let net = &facts.net;
    let mut out = Vec::new();
    let Some(active) = net.active() else {
        out.push(
            Check::new(M, "connection", LINK, "Connexion active")
                .finding(if net.adapters.is_empty() { "Aucune carte réseau connectée détectée." } else { "Aucune route par défaut : pas d’accès à Internet détecté." }),
        );
        return out;
    };
    let speed = if active.link_mbps >= 1000 { format!("{} Gbit/s", active.link_mbps as f64 / 1000.0) } else { format!("{} Mbit/s", active.link_mbps) };
    if active.wifi {
        let mut lines = vec![format!("Wi-Fi via {} ({speed})", active.description)];
        if let Some(w) = &net.wifi {
            lines.push(format!("Réseau « {} » — signal {} %, canal {} ({}), {}", w.ssid, w.signal, w.channel, w.band, w.radio));
        }
        out.push(
            Check::new(M, "wired", LINK, "Connexion en Wi-Fi")
                .finding(lines.join("\n"))
                .status(if facts.laptop { Status::Info } else { Status::Optional })
                .advice("Pour jouer en ligne, un câble Ethernet reste le plus stable. À défaut : CPL (courant porteur) ou Wi-Fi 6/6E à proximité de la box.")
                .risk(Level::Low, "Aucun : achat d’un câble.")
                .impact(Level::High, "Élevé : le Wi-Fi ajoute de la gigue et des pertes ponctuelles (pics de ping)."),
        );
        if let Some(w) = &net.wifi {
            if w.signal < 60 {
                out.push(
                    Check::new(M, "wifi-signal", LINK, "Signal Wi-Fi faible")
                        .finding(format!("Signal : {} %", w.signal))
                        .status(Status::Recommended)
                        .advice("Rapprocher le PC de la box, dégager l’antenne (pas derrière le boîtier métallique), ou ajouter un répéteur/système mesh.")
                        .risk(Level::Low, "Aucun.")
                        .impact(Level::High, "Élevé : débit réduit et pertes de paquets."),
                );
            }
            if (1..=14).contains(&w.channel) {
                out.push(
                    Check::new(M, "wifi-band", LINK, "Wi-Fi en 2,4 GHz")
                        .finding(format!("Canal {} : bande 2,4 GHz, souvent encombrée par les voisins.", w.channel))
                        .status(Status::Optional)
                        .advice("Se connecter au réseau 5 GHz (ou 6 GHz) de la box : séparer les noms des réseaux dans l’interface de la box si besoin.")
                        .risk(Level::Low, "Faible : la portée du 5 GHz est plus courte à travers les murs.")
                        .impact(Level::Medium, "Modéré : débit plus élevé et moins d’interférences."),
                );
            }
        }
    } else {
        let check = Check::new(M, "wired", LINK, "Connexion filaire").finding(format!("{} — {speed}", active.description));
        out.push(if active.link_mbps > 0 && active.link_mbps <= 100 {
            check
                .status(Status::Recommended)
                .advice("La liaison est négociée à 100 Mbit/s : remplacer le câble (catégorie 5e ou mieux) ou changer de port sur la box. Un câble abîmé ou avec seulement 4 fils limite à 100 Mbit/s.")
                .risk(Level::Low, "Aucun.")
                .impact(Level::Medium, "Modéré : limite les téléchargements si ta connexion dépasse 100 Mbit/s.")
        } else {
            check.status(Status::Optimal)
        });
    }
    if !net.vpn.is_empty() {
        out.push(
            Check::new(M, "vpn", LINK, "VPN actif")
                .finding(net.vpn.join(", "))
                .advice("Un VPN ajoute de la latence : le désactiver pendant les parties sauf besoin particulier."),
        );
    }
    out
}

fn quality(facts: &Facts) -> Vec<Check> {
    let net = &facts.net;
    let mut out = Vec::new();
    let find = |label: &str| net.pings.iter().find(|p| p.label == label).and_then(|p| p.stats().map(|s| (p, s)));
    if let Some((probe, s)) = find(GATEWAY) {
        let check = Check::new(M, "gateway-latency", QUALITY, "Liaison avec la box / le routeur").finding(format!("{} : {}", probe.host, describe(&s)));
        out.push(if s.loss >= 5.0 || s.median > 10.0 {
            check
                .status(Status::Problem)
                .advice("Le problème est entre le PC et la box : vérifier le câble ou le Wi-Fi, redémarrer la box, mettre à jour le pilote de la carte réseau.")
                .risk(Level::Low, "Aucun.")
                .impact(Level::High, "Élevé : toute la connexion en souffre.")
        } else {
            check.status(Status::Optimal)
        });
    }
    let internet: Vec<(&Probe, ProbeStats)> = net.pings.iter().filter(|p| p.label != GATEWAY).filter_map(|p| p.stats().map(|s| (p, s))).collect();
    if !internet.is_empty() {
        let worst_loss = internet.iter().map(|(_, s)| s.loss).fold(0.0, f64::max);
        let best_median = internet.iter().map(|(_, s)| s.median).filter(|m| !m.is_nan()).fold(f64::INFINITY, f64::min);
        let worst_jitter = internet.iter().map(|(_, s)| s.jitter).filter(|j| !j.is_nan()).fold(0.0, f64::max);
        let finding = internet.iter().map(|(p, s)| format!("{} : {}", p.host, describe(s))).collect::<Vec<_>>().join("\n");
        let check = Check::new(M, "internet-latency", QUALITY, "Latence et stabilité vers Internet").finding(finding);
        out.push(if worst_loss >= 5.0 {
            check
                .status(Status::Problem)
                .advice("Des paquets sont perdus : si la box répond bien, contacter le fournisseur d’accès ; sinon voir la liaison avec la box.")
                .risk(Level::Low, "Aucun.")
                .impact(Level::High, "Élevé : téléportations et déconnexions en jeu.")
        } else if worst_jitter > 15.0 {
            check
                .status(Status::Recommended)
                .advice("La latence varie beaucoup (gigue) : un téléchargement ou un streaming en cours sur le réseau, ou le Wi-Fi, en sont souvent la cause. Activer la QoS de la box si elle existe.")
                .risk(Level::Low, "Aucun.")
                .impact(Level::Medium, "Modéré : sensation de lag irrégulier.")
        } else if best_median > 60.0 {
            check
                .status(Status::Manual)
                .advice("La latence est élevée même vers les serveurs les plus proches : connexion satellite/4G, VPN, ou réseau saturé.")
                .risk(Level::Low, "Aucun.")
                .impact(Level::Medium, "Modéré : réactivité en jeu.")
        } else {
            check.status(Status::Optimal)
        });
    }
    out
}

fn dns_label(servers: &[String]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for server in servers {
        let name = provider_of(server).unwrap_or("fournisseur d’accès / box");
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.join(" + ")
}

/// Static DNS servers currently stored for the adapter, as `DnsChange::before` expects them.
fn static_before(reg: &impl RegRead, active: &Adapter) -> Vec<String> {
    let path = format!(r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{}", active.guid);
    match reg.get(Hive::Hklm, &path, "NameServer") {
        Some(Val::Str(s)) => s.split([',', ' ']).filter(|x| !x.is_empty()).map(String::from).collect(),
        _ => active.static_dns.clone(),
    }
}

const DNS_RISK: &str = "Faible : réversible depuis le journal. Les éventuels noms locaux fournis par la box (ex. imprimante) ou un contrôle parental lié aux DNS de la box ne fonctionneront plus.";
const DNS_IMPACT: &str = "Faible à modéré : accélère l’ouverture des pages et la connexion aux services ; n’influe pas sur le ping en jeu.";

fn dns(reg: &impl RegRead, facts: &Facts) -> Vec<Check> {
    let net = &facts.net;
    let Some(active) = net.active() else { return Vec::new() };
    let times: Vec<(&Probe, ProbeStats)> = net.dns_times.iter().filter_map(|p| p.stats().map(|s| (p, s))).collect();
    let current = times.iter().find(|(p, _)| p.label == CURRENT);
    let mut ranked: Vec<&(&Probe, ProbeStats)> = times.iter().filter(|(p, s)| p.label != CURRENT && !s.median.is_nan()).collect();
    ranked.sort_by(|a, b| (a.1.loss, a.1.median).partial_cmp(&(b.1.loss, b.1.median)).unwrap_or(std::cmp::Ordering::Equal));
    let best = ranked.first().filter(|(_, s)| s.loss == 0.0);
    let lines: Vec<String> = times
        .iter()
        .map(|(p, s)| format!("{} ({}) : {} médiane, {:.0} % d’échecs", p.label, p.host, ms(s.median), s.loss))
        .collect();
    let check = Check::new(M, "dns", DNS, "Serveurs DNS (résolution des noms)").finding(format!(
        "{} : {} — {}\n{}",
        active.name,
        if active.static_dns.is_empty() { "automatique (DHCP)" } else { "manuel" },
        if active.dns.is_empty() { "aucun".into() } else { format!("{} ({})", active.dns.join(", "), dns_label(&active.dns)) },
        lines.join("\n")
    ));
    let (Some((_, cur)), Some((best_probe, best_stats))) = (current, best) else {
        return vec![check];
    };
    let failing = cur.loss > 0.0;
    let slower = cur.median - best_stats.median > 15.0;
    let public_already = active.dns.first().is_some_and(|d| provider_of(d).is_some());
    let same_provider = match active.dns.as_slice() {
        [first, second, ..] => provider_of(first).is_some() && provider_of(first) == provider_of(second),
        _ => false,
    };
    if !failing && !same_provider && (!slower || public_already) {
        return vec![check.status(Status::Optimal)];
    }
    // The secondary server always comes from another provider than the primary.
    let primary = PROVIDERS.iter().find(|(n, _)| *n == best_probe.label);
    let secondary = ranked.iter().find_map(|(p, _)| PROVIDERS.iter().find(|(n, _)| *n == p.label && *n != best_probe.label));
    let (Some((name, ips)), Some((second_name, second_ips))) = (primary, secondary) else { return vec![check] };
    let after = vec![ips[0].to_string(), second_ips[0].to_string()];
    vec![check
        .status(if failing { Status::Recommended } else { Status::Optional })
        .advice(format!(
            "Utiliser {} ({name}) en DNS primaire et {} ({second_name}) en secondaire sur {} : {}. Le benchmark DNS ci-dessus compare davantage de serveurs.",
            after[0],
            after[1],
            active.name,
            match (failing, same_provider && !slower) {
                (true, _) => "résolution plus rapide et sans échec",
                (false, true) => "le primaire et le secondaire actuels viennent du même fournisseur ; avec deux fournisseurs différents, l’un prend le relais si l’autre tombe en panne",
                (false, false) => "résolution plus rapide",
            }
        ))
        .risk(Level::Low, DNS_RISK)
        .impact(if failing { Level::Medium } else { Level::Low }, DNS_IMPACT)
        .action(Action::Dns(DnsChange {
            adapter_guid: active.guid.clone(),
            adapter: active.name.clone(),
            before: static_before(reg, active),
            after,
        }))]
}

pub const BENCHMARK_ID: &str = "dns-benchmark";
pub const BENCHMARK_CATEGORY: &str = "Benchmark DNS";

/// Recommendation built from an on-demand DNS benchmark: fastest resolver as primary, fastest one
/// from another provider as secondary.
pub fn benchmark_check(reg: &impl RegRead, facts: &Facts, report: &DnsReport) -> Option<Check> {
    let active = facts.net.active()?;
    let (primary, secondary) = report.pick()?;
    let after = vec![primary.ip.clone(), secondary.ip.clone()];
    let ms = |r: &DnsRow| r.median.map_or("—".into(), |m| format!("{m:.0} ms"));
    let check = Check::new(M, BENCHMARK_ID, BENCHMARK_CATEGORY, "Utiliser les DNS les plus rapides du benchmark").finding(format!(
        "Primaire : {} ({}) — {}\nSecondaire : {} ({}) — {}",
        primary.ip,
        primary.provider.unwrap_or("?"),
        ms(primary),
        secondary.ip,
        secondary.provider.unwrap_or("?"),
        ms(secondary)
    ));
    let before = static_before(reg, active);
    if before == after {
        return Some(check.status(Status::Optimal).advice(format!("{} utilise déjà ces serveurs DNS.", active.name)));
    }
    let current_best = report.rows.iter().filter(|r| r.current).filter_map(|r| r.median.map(|m| (m, r.failure_rate()))).next();
    let worth_it = match current_best {
        Some((median, failures)) => failures > MAX_FAILURE_RATE || median - primary.median.unwrap_or(median) > 5.0,
        None => true,
    };
    Some(
        check
            .status(if worth_it { Status::Recommended } else { Status::Optional })
            .advice(format!(
                "Configurer ces deux serveurs sur {} (actuellement {}). Le secondaire vient toujours d’un autre fournisseur que le primaire : si l’un tombe en panne, l’autre prend le relais.",
                active.name,
                if active.dns.is_empty() { "aucun".into() } else { format!("{} — {}", active.dns.join(", "), dns_label(&active.dns)) }
            ))
            .risk(Level::Low, DNS_RISK)
            .impact(if worth_it { Level::Medium } else { Level::Low }, DNS_IMPACT)
            .admin(true)
            .action(Action::Dns(DnsChange { adapter_guid: active.guid.clone(), adapter: active.name.clone(), before, after })),
    )
}

fn proxy(reg: &impl RegRead) -> Option<Check> {
    let settings = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";
    if reg.get(Hive::Hkcu, settings, "ProxyEnable") != Some(Val::Dword(1)) {
        return None;
    }
    let server = match reg.get(Hive::Hkcu, settings, "ProxyServer") {
        Some(Val::Str(s)) => s,
        _ => "?".into(),
    };
    Some(
        Check::new(M, "proxy", LINK, "Proxy configuré")
            .finding(format!("Proxy : {server}"))
            .status(Status::Manual)
            .advice("Si tu n’as pas configuré ce proxy toi-même (ou ton entreprise), le désactiver : certains logiciels indésirables en installent un pour espionner la navigation.")
            .risk(Level::Low, "Faible : si le proxy est nécessaire (réseau d’entreprise), certains sites ne s’ouvriront plus.")
            .impact(Level::Medium, "Modéré : sécurité et vitesse de navigation.")
            .open("ms-settings:network-proxy"),
    )
}

pub fn checks(reg: &impl RegRead, facts: &Facts) -> Vec<Check> {
    let mut out = link(facts);
    out.extend(quality(facts));
    out.extend(dns(reg, facts));
    out.extend(proxy(reg));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::Adapter;
    use crate::registry::fake::Fake;

    fn probe(label: &str, host: &str, samples: &[i64]) -> Probe {
        Probe { label: label.into(), host: host.into(), samples: samples.to_vec() }
    }

    #[test]
    fn proposes_faster_dns_with_registry_state_as_before() {
        let mut facts = Facts::default();
        facts.net.active_index = Some(7);
        facts.net.adapters = vec![Adapter { index: 7, guid: "{ABC}".into(), name: "Ethernet".into(), link_mbps: 1000, dns: vec!["192.168.1.1".into()], ..Default::default() }];
        facts.net.dns_times = vec![probe(CURRENT, "192.168.1.1", &[60, 70, 80]), probe("Cloudflare", "1.1.1.1", &[10, 12, 11]), probe("Google", "8.8.8.8", &[20, 20, -1])];
        let reg = Fake::default();
        let checks = checks(&reg, &facts);
        let dns = checks.iter().find(|c| c.id == "dns").unwrap();
        assert_eq!(dns.status, Status::Optional);
        match &dns.action {
            Some(Action::Dns(change)) => {
                assert_eq!(change.after, ["1.1.1.1", "8.8.8.8"]);
                assert!(change.before.is_empty());
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(checks.iter().find(|c| c.id == "wired").unwrap().status, Status::Optimal);
    }

    #[test]
    fn public_dns_already_used_is_fine() {
        let mut facts = Facts::default();
        facts.net.active_index = Some(1);
        facts.net.adapters = vec![Adapter { index: 1, dns: vec!["1.1.1.1".into()], ..Default::default() }];
        facts.net.dns_times = vec![probe(CURRENT, "1.1.1.1", &[40]), probe("Quad9", "9.9.9.9", &[10])];
        let checks = checks(&Fake::default(), &facts);
        assert_eq!(checks.iter().find(|c| c.id == "dns").unwrap().status, Status::Optimal);
    }

    #[test]
    fn same_provider_primary_and_secondary_is_not_optimal() {
        let mut facts = Facts::default();
        facts.net.active_index = Some(1);
        facts.net.adapters = vec![Adapter { index: 1, dns: vec!["1.1.1.1".into(), "1.0.0.1".into()], ..Default::default() }];
        facts.net.dns_times = vec![probe(CURRENT, "1.1.1.1", &[10]), probe("Cloudflare", "1.1.1.1", &[10]), probe("Quad9", "9.9.9.9", &[12])];
        let checks = checks(&Fake::default(), &facts);
        let dns = checks.iter().find(|c| c.id == "dns").unwrap();
        assert_eq!(dns.status, Status::Optional);
        match &dns.action {
            Some(Action::Dns(change)) => assert_eq!(change.after, ["1.1.1.1", "9.9.9.9"]),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn benchmark_check_mixes_providers_and_detects_current_setup() {
        let mut facts = Facts::default();
        facts.net.active_index = Some(3);
        facts.net.adapters = vec![Adapter { index: 3, guid: "{G}".into(), name: "Wi-Fi".into(), dns: vec!["192.168.1.1".into()], ..Default::default() }];
        let row = |provider, ip: &str, median| DnsRow { provider: Some(provider), ip: ip.into(), current: false, median: Some(median), failures: 0, total: 24 };
        let report = DnsReport { rows: vec![row("Cloudflare", "1.1.1.1", 8.0), row("Cloudflare", "1.0.0.1", 9.0), row("Quad9", "9.9.9.9", 12.0)] };
        let check = benchmark_check(&Fake::default(), &facts, &report).unwrap();
        assert!(check.admin);
        match &check.action {
            Some(Action::Dns(change)) => assert_eq!(change.after, ["1.1.1.1", "9.9.9.9"]),
            other => panic!("{other:?}"),
        }
        let path = r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{G}";
        let reg = Fake::default().with(Hive::Hklm, path, "NameServer", Val::Str("1.1.1.1,9.9.9.9".into()));
        let done = benchmark_check(&reg, &facts, &report).unwrap();
        assert_eq!((done.status, done.action.is_none()), (Status::Optimal, true));
    }
}
