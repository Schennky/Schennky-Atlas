use crate::checks::{dword, Action, Check, Level, Module, RegChange, Status, Tweak};
use crate::facts::{gib, Events, Facts};
use crate::registry::{Hive, RegRead, Val};

const M: Module = Module::Diagnostics;
const CRASHES: &str = "Plantages et redémarrages";
const HARDWARE: &str = "Erreurs matérielles";
const SLOW: &str = "Lenteurs";
const STARTUP: &str = "Programmes au démarrage";

const RELIABILITY: &str = "perfmon.exe /rel";

fn bugcheck_name(code: u64) -> Option<&'static str> {
    Some(match code {
        0x0A => "IRQL_NOT_LESS_OR_EQUAL — pilote défectueux",
        0x19 => "BAD_POOL_HEADER — pilote ou mémoire",
        0x1A => "MEMORY_MANAGEMENT — souvent la RAM (profil XMP/EXPO instable ?)",
        0x3B => "SYSTEM_SERVICE_EXCEPTION — pilote ou fichier système",
        0x50 => "PAGE_FAULT_IN_NONPAGED_AREA — pilote ou RAM",
        0x9F => "DRIVER_POWER_STATE_FAILURE — pilote lors d’une mise en veille/réveil",
        0xD1 => "DRIVER_IRQL_NOT_LESS_OR_EQUAL — pilote réseau, audio ou USB souvent",
        0xEF => "CRITICAL_PROCESS_DIED — processus système arrêté (disque, fichiers système)",
        0x101 => "CLOCK_WATCHDOG_TIMEOUT — processeur instable (overclock, undervolt, BIOS)",
        0x116 => "VIDEO_TDR_FAILURE — pilote ou carte graphique",
        0x124 => "WHEA_UNCORRECTABLE_ERROR — erreur matérielle (CPU, RAM, overclock)",
        0x133 => "DPC_WATCHDOG_VIOLATION — pilote ou firmware de SSD",
        0x139 => "KERNEL_SECURITY_CHECK_FAILURE — pilote ou RAM",
        0x154 => "UNEXPECTED_STORE_EXCEPTION — disque ou pilote de stockage",
        0x18B => "SECURE_KERNEL_ERROR — noyau sécurisé (VBS/HVCI), pilote ou firmware",
        _ => return None,
    })
}

fn describe_bugcheck(raw: &str) -> String {
    let hex = raw.trim().trim_start_matches("0x").trim_start_matches("0X");
    match u64::from_str_radix(hex, 16).ok().and_then(bugcheck_name) {
        Some(name) => format!("{raw} : {name}"),
        None => raw.to_string(),
    }
}

fn when(events: &Events) -> String {
    match events.last_days_ago {
        Some(0) => "dernier aujourd’hui".into(),
        Some(d) => format!("dernier il y a {d} j"),
        None => String::new(),
    }
}

fn crashes(facts: &Facts) -> Vec<Check> {
    let d = &facts.diag;
    let mut out = Vec::new();
    let bsod = Check::new(M, "bugchecks", CRASHES, "Écrans bleus (BSOD) sur 30 jours");
    out.push(if d.bugchecks.count == 0 {
        bsod.finding("Aucun écran bleu enregistré.").status(Status::Optimal)
    } else {
        let mut lines = vec![format!("{} écran(s) bleu(s), {}.", d.bugchecks.count, when(&d.bugchecks))];
        lines.extend(d.bugchecks.details.iter().map(|c| format!("  • {}", describe_bugcheck(c))));
        if let Some(n) = d.minidumps.filter(|n| *n > 0) {
            lines.push(format!("{n} fichier(s) de vidage dans C:\\Windows\\Minidump (analysables avec WinDbg ou BlueScreenView)."));
        }
        bsod.finding(lines.join("\n"))
            .status(Status::Problem)
            .advice("Mettre à jour le BIOS, le chipset et les pilotes graphiques/réseau ; si un overclock, un undervolt ou un profil XMP/EXPO est actif, tester sans. Le Moniteur de fiabilité montre ce qui s’est passé juste avant.")
            .risk(Level::Low, "Aucun : ouverture du Moniteur de fiabilité.")
            .impact(Level::High, "Élevé : un écran bleu fait perdre le travail en cours et peut corrompre des fichiers.")
            .open(RELIABILITY)
    });

    let shutdowns = Check::new(M, "unexpected-shutdowns", CRASHES, "Arrêts brutaux (coupure ou redémarrage forcé)");
    let n = d.unexpected_shutdowns.count;
    out.push(if n == 0 {
        shutdowns.finding("Aucun arrêt inattendu.").status(Status::Optimal)
    } else {
        shutdowns
            .finding(format!("{n} redémarrage(s) sans arrêt propre, {}.", when(&d.unexpected_shutdowns)))
            .status(if n >= 3 { Status::Problem } else { Status::Manual })
            .advice("Si ce n’est pas toi qui as coupé le courant ou maintenu le bouton : vérifier l’alimentation (puissance, câbles PCIe séparés), les températures et la stabilité de la RAM/CPU. Ces arrêts incluent aussi ceux qui ont suivi un écran bleu.")
            .risk(Level::Low, "Aucun : ouverture du Moniteur de fiabilité.")
            .impact(if n >= 3 { Level::High } else { Level::Medium }, "Un PC qui s’éteint seul indique souvent un problème d’alimentation ou de stabilité.")
            .open(RELIABILITY)
    });

    if !d.app_crashes.is_empty() {
        let total: u32 = d.app_crashes.iter().map(|c| c.count).sum();
        out.push(
            Check::new(M, "app-crashes", CRASHES, "Applications qui plantent ou ne répondent plus")
                .finding(
                    d.app_crashes
                        .iter()
                        .map(|c| format!("{} : {} fois", c.name, c.count))
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
                .status(if total >= 10 { Status::Manual } else { Status::Info })
                .advice("Mettre à jour ou réinstaller les applications listées ; si ce sont des composants de Windows (explorer, ShellExperienceHost…), lancer « sfc /scannow » dans un terminal administrateur.")
                .risk(Level::Low, "Aucun.")
                .impact(Level::Medium, "Modéré : stabilité au quotidien.")
                .open(RELIABILITY),
        );
    }
    out
}

fn hardware_errors(facts: &Facts) -> Vec<Check> {
    let d = &facts.diag;
    let mut out = Vec::new();
    let summary = |id: &'static str, title: &'static str, ev: &Events, advice: &'static str, impact: &'static str| {
        let check = Check::new(M, id, HARDWARE, title);
        if ev.count == 0 {
            check.finding("Aucune erreur sur 30 jours.").status(Status::Optimal)
        } else {
            let mut lines = vec![format!("{} erreur(s), {}.", ev.count, when(ev))];
            lines.extend(ev.details.iter().take(4).map(|s| format!("  • {s}")));
            check
                .finding(lines.join("\n"))
                .status(Status::Problem)
                .advice(advice)
                .risk(Level::Low, "Aucun : ouverture de l’Observateur d’événements.")
                .impact(Level::High, impact)
                .open("eventvwr.msc")
        }
    };
    out.push(summary(
        "whea",
        "Erreurs matérielles signalées par le processeur (WHEA)",
        &d.whea,
        "Ces erreurs viennent du CPU, de la RAM ou du bus PCIe : retirer tout overclock/undervolt (y compris PBO/Curve Optimizer), tester sans profil XMP/EXPO, mettre à jour le BIOS.",
        "Élevé : signe d’instabilité matérielle pouvant mener à des plantages ou à des corruptions de données.",
    ));
    out.push(summary(
        "gpu-resets",
        "Pilote graphique réinitialisé (écran noir puis retour)",
        &d.gpu_resets,
        "Mettre à jour le pilote graphique (désinstallation propre avec DDU si besoin), retirer l’overclock GPU, vérifier l’alimentation et les câbles PCIe.",
        "Élevé : provoque des plantages de jeux et des écrans noirs.",
    ));
    out.push(summary(
        "disk-errors",
        "Erreurs de disque ou de contrôleur de stockage",
        &d.disk_errors,
        "Sauvegarder les données importantes, vérifier les câbles SATA, mettre à jour le firmware du SSD et lancer « chkdsk /scan ».",
        "Élevé : des erreurs disque précèdent souvent une panne ou des pertes de fichiers.",
    ));
    for disk in &d.disk_health {
        let mut issues = Vec::new();
        if !disk.health.is_empty() && !disk.health.eq_ignore_ascii_case("Healthy") {
            issues.push(format!("état « {} »", disk.health));
        }
        if disk.read_errors.is_some_and(|e| e > 0) {
            issues.push(format!("{} erreur(s) de lecture non corrigées", disk.read_errors.unwrap_or(0)));
        }
        if disk.wear.is_some_and(|w| w >= 80) {
            issues.push(format!("usure {} %", disk.wear.unwrap_or(0)));
        }
        if disk.temperature.is_some_and(|t| t >= 70) {
            issues.push(format!("température {} °C", disk.temperature.unwrap_or(0)));
        }
        let mut details = vec![format!("État : {}", if disk.health.is_empty() { "?" } else { &disk.health })];
        if let Some(t) = disk.temperature {
            details.push(format!("{t} °C"));
        }
        if let Some(w) = disk.wear {
            details.push(format!("usure {w} %"));
        }
        let check = Check::new(M, format!("disk-health-{}", disk.name), HARDWARE, format!("Santé du disque : {}", disk.name))
            .finding(details.join(" · "));
        out.push(if issues.is_empty() {
            check.status(Status::Optimal)
        } else {
            check
                .finding(format!("Problème : {}", issues.join(", ")))
                .status(Status::Problem)
                .advice("Sauvegarder immédiatement les données de ce disque et envisager son remplacement. Une température élevée se corrige avec un dissipateur ou un meilleur flux d’air.")
                .risk(Level::Low, "Aucun.")
                .impact(Level::High, "Élevé : risque de perte de données.")
        });
    }
    out
}

fn slowness(reg: &impl RegRead, facts: &Facts) -> Vec<Check> {
    let d = &facts.diag;
    let mut out = Vec::new();
    if let Some(hours) = d.uptime_hours {
        let check = Check::new(M, "uptime", SLOW, "Temps depuis le dernier redémarrage")
            .finding(format!("{} j {} h", hours / 24, hours % 24));
        out.push(if hours > 168 {
            check
                .status(Status::Recommended)
                .advice("Redémarrer le PC. Avec le démarrage rapide, « Arrêter » ne remet pas Windows à zéro : seul « Redémarrer » le fait.")
                .risk(Level::Low, "Aucun : ferme tes programmes avant.")
                .impact(Level::Medium, "Modéré : libère la mémoire, termine les mises à jour et relance les pilotes.")
        } else {
            check.status(Status::Optimal)
        });
    }
    if facts.pending_reboot == Some(true) {
        out.push(
            Check::new(M, "pending-reboot", SLOW, "Redémarrage en attente")
                .finding("Windows attend un redémarrage pour terminer une mise à jour ou une installation.")
                .status(Status::Recommended)
                .advice("Redémarrer le PC.")
                .risk(Level::Low, "Aucun.")
                .impact(Level::Medium, "Modéré : des mises à jour à moitié installées peuvent ralentir ou bloquer d’autres installations."),
        );
    }
    out.push(
        Tweak {
            id: "fast-startup",
            module: M,
            category: SLOW,
            title: "Démarrage rapide de Windows",
            advice: "Désactiver le démarrage rapide pour que « Arrêter » reparte vraiment de zéro (pilotes et noyau rechargés).",
            status: Status::Optional,
            risk: Level::Low,
            risk_note: "Faible : le démarrage à froid prend quelques secondes de plus.",
            impact: Level::Medium,
            impact_note: "Modéré : corrige des problèmes de pilotes et de mises à jour qui persistent après un arrêt ; évite les soucis en double démarrage.",
            restart: Some("Prochain arrêt"),
            values: vec![(Hive::Hklm, r"SYSTEM\CurrentControlSet\Control\Session Manager\Power", "HiberbootEnabled", Some(dword(1)), dword(0))],
        }
        .check(reg),
    );
    if d.memory_total_kb > 0 {
        let used = 100 - d.memory_free_kb * 100 / d.memory_total_kb;
        let commit = if d.commit_total_kb > 0 { 100 - d.commit_free_kb * 100 / d.commit_total_kb } else { 0 };
        let mut lines = vec![format!(
            "RAM utilisée : {used} % ({} sur {})",
            gib((d.memory_total_kb - d.memory_free_kb) * 1024),
            gib(d.memory_total_kb * 1024)
        )];
        if commit > 0 {
            lines.push(format!("Mémoire engagée (RAM + fichier d’échange) : {commit} %"));
        }
        if !d.top_memory.is_empty() {
            lines.push("Plus gros consommateurs :".into());
            lines.extend(d.top_memory.iter().take(5).map(|u| format!("  • {} — {} Mo", u.name, u.value)));
        }
        let check = Check::new(M, "memory-usage", SLOW, "Utilisation de la mémoire").finding(lines.join("\n"));
        out.push(if used > 85 || commit > 90 {
            check
                .status(Status::Recommended)
                .advice("Fermer les programmes gourmands listés, réduire les programmes au démarrage ; si c’est fréquent, ajouter de la RAM.")
                .risk(Level::Low, "Aucun.")
                .impact(Level::High, "Élevé : quand la RAM est pleine, Windows utilise le disque et tout ralentit.")
                .open("taskmgr.exe")
        } else {
            check.status(Status::Optimal)
        });
    }
    if let Some(load) = d.cpu_load {
        let mut lines = vec![format!("Charge actuelle : {load} %")];
        lines.extend(d.top_cpu.iter().take(5).map(|u| format!("  • {} — {} %", u.name, u.value)));
        let check = Check::new(M, "cpu-usage", SLOW, "Charge du processeur au repos").finding(lines.join("\n"));
        out.push(if load > 50 {
            check
                .status(Status::Manual)
                .advice("Un programme occupe le processeur alors que le PC devrait être au repos : identifier le processus dans le Gestionnaire des tâches (mise à jour, indexation, ou logiciel indésirable).")
                .risk(Level::Low, "Aucun.")
                .impact(Level::Medium, "Modéré : moins de puissance disponible et ventilateurs plus bruyants.")
                .open("taskmgr.exe")
        } else {
            check.status(Status::Optimal)
        });
    }
    if facts.pagefile_auto == Some(false) {
        out.push(
            Check::new(M, "pagefile", SLOW, "Fichier d’échange géré manuellement")
                .finding("La taille du fichier d’échange n’est pas gérée automatiquement par Windows.")
                .advice("Si tu as des messages « mémoire insuffisante » ou des plantages de jeux, revenir à « Gestion automatique » (sysdm.cpl > Avancé > Performances > Avancé).")
                .open("SystemPropertiesPerformance.exe"),
        );
    }
    out
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_WOW: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const APPROVED_32: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32";
/// Value written by the Task Manager when a startup entry is disabled.
pub const STARTUP_DISABLED: [u8; 12] = [3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

fn startup(reg: &impl RegRead) -> Vec<Check> {
    let sources = [(Hive::Hkcu, RUN, APPROVED), (Hive::Hklm, RUN, APPROVED), (Hive::Hklm, RUN_WOW, APPROVED_32)];
    let mut out = Vec::new();
    for (hive, run, approved) in sources {
        for (name, command) in reg.values(hive, run) {
            let Val::Str(command) = command else { continue };
            let lower = format!("{name} {command}").to_lowercase();
            if lower.contains("securityhealth") || lower.contains("windows defender") {
                continue;
            }
            let state = reg.get(hive, approved, &name);
            if matches!(&state, Some(Val::Binary(b)) if b.first().is_some_and(|x| x % 2 == 1)) {
                continue;
            }
            out.push(
                Check::new(M, format!("startup-{}-{}-{name}", hive.name(), approved.ends_with("32")), STARTUP, format!("Lancement automatique : {name}"))
                    .finding(format!("{} — {command}", hive.name()))
                    .advice("Empêcher ce programme de se lancer à l’ouverture de session (comme le Gestionnaire des tâches).")
                    .status(Status::Optional)
                    .risk(Level::Low, "Faible : le programme ne démarre plus tout seul. Garde les utilitaires de pilotes audio, de périphériques ou de VPN si tu en as besoin.")
                    .impact(Level::Low, "Faible à modéré selon le programme : démarrage plus rapide, moins de RAM et de processus en arrière-plan.")
                    .restart("Prochaine ouverture de session")
                    .action(Action::Registry(vec![RegChange {
                        hive,
                        path: approved.into(),
                        name,
                        before: state,
                        after: Some(Val::Binary(STARTUP_DISABLED.to_vec())),
                    }])),
            );
        }
    }
    if out.is_empty() {
        out.push(
            Check::new(M, "startup-none", STARTUP, "Programmes au démarrage")
                .finding("Aucun programme tiers actif dans les clés Run du registre.")
                .status(Status::Optimal),
        );
    }
    out
}

pub fn checks(reg: &impl RegRead, facts: &Facts) -> Vec<Check> {
    let mut out = Vec::new();
    if facts.diag.memory_total_kb > 0 || facts.diag.uptime_hours.is_some() {
        out.extend(crashes(facts));
        out.extend(hardware_errors(facts));
    }
    out.extend(slowness(reg, facts));
    out.extend(startup(reg));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::Counted;
    use crate::registry::fake::Fake;

    #[test]
    fn names_known_bugchecks() {
        assert!(describe_bugcheck("0x0000018b").contains("SECURE_KERNEL_ERROR"));
        assert!(describe_bugcheck("0x0000009F").contains("DRIVER_POWER_STATE_FAILURE"));
        assert_eq!(describe_bugcheck("0x00000abc"), "0x00000abc");
    }

    #[test]
    fn reports_crashes_and_disabled_startup_is_skipped() {
        let mut facts = Facts::default();
        facts.diag.uptime_hours = Some(3);
        facts.diag.bugchecks = Events { count: 2, last_days_ago: Some(4), details: vec!["0x0000009f".into()] };
        facts.diag.unexpected_shutdowns = Events { count: 5, ..Default::default() };
        facts.diag.app_crashes = vec![Counted { name: "game.exe".into(), count: 3 }];
        let reg = Fake::default()
            .with(Hive::Hkcu, RUN, "Steam", Val::Str("steam.exe -silent".into()))
            .with(Hive::Hkcu, RUN, "Old", Val::Str("old.exe".into()))
            .with(Hive::Hkcu, APPROVED, "Old", Val::Binary(STARTUP_DISABLED.to_vec()));
        let checks = checks(&reg, &facts);
        let status = |id: &str| checks.iter().find(|c| c.id == id).map(|c| c.status);
        assert_eq!(status("bugchecks"), Some(Status::Problem));
        assert_eq!(status("unexpected-shutdowns"), Some(Status::Problem));
        assert_eq!(status("whea"), Some(Status::Optimal));
        assert!(status("startup-HKCU-false-Steam").is_some());
        assert!(status("startup-HKCU-false-Old").is_none());
    }
}
