use crate::checks::{dword, Action, Check, Cleanup, Level, Module, Status, Tweak};
use crate::cleanup::Spot;
use crate::facts::{gib, Facts};
use crate::registry::{Hive, RegRead};

const M: Module = Module::Storage;
const SPACE: &str = "Espace disque";
const CLEAN: &str = "Fichiers à nettoyer";
const BIG: &str = "Gros fichiers et dossiers";

const GIB: u64 = 1024 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;

struct SpotInfo {
    title: &'static str,
    advice: &'static str,
    risk: Level,
    risk_note: &'static str,
}

fn spot_info(id: &str) -> SpotInfo {
    let safe = "Faible : fichiers temporaires que Windows ou les applications recréent si besoin. Les fichiers en cours d’utilisation sont ignorés.";
    match id {
        "temp-user" => SpotInfo {
            title: "Fichiers temporaires de ton compte",
            advice: "Supprimer les fichiers temporaires de plus de 24 h (%TEMP%).",
            risk: Level::Low,
            risk_note: safe,
        },
        "temp-windows" => SpotInfo {
            title: "Fichiers temporaires de Windows",
            advice: "Supprimer les fichiers de plus de 24 h dans C:\\Windows\\Temp.",
            risk: Level::Low,
            risk_note: safe,
        },
        "shader-cache" => SpotInfo {
            title: "Caches de shaders (DirectX, NVIDIA, AMD, Intel)",
            advice: "Vider les caches de shaders : utile après une mise à jour de pilote ou en cas de saccades/artefacts persistants.",
            risk: Level::Medium,
            risk_note: "Modéré : les premiers lancements de chaque jeu saccadent le temps que les shaders soient recompilés.",
        },
        "update-cache" => SpotInfo {
            title: "Fichiers d’installation de Windows Update déjà appliqués",
            advice: "Vider le dossier de téléchargement de Windows Update.",
            risk: Level::Low,
            risk_note: "Faible : une mise à jour en cours de téléchargement devra reprendre depuis le début.",
        },
        "delivery-optimization" => SpotInfo {
            title: "Cache d’optimisation de la distribution",
            advice: "Vider le cache de partage des mises à jour entre PC.",
            risk: Level::Low,
            risk_note: safe,
        },
        "crash-dumps" => SpotInfo {
            title: "Vidages de plantage des applications",
            advice: "Supprimer les fichiers de vidage laissés par les applications qui ont planté.",
            risk: Level::Low,
            risk_note: "Faible : ces fichiers ne servent qu’aux développeurs pour analyser un plantage.",
        },
        "error-reports" => SpotInfo {
            title: "Rapports d’erreurs Windows",
            advice: "Supprimer les rapports d’erreurs archivés et en file d’attente.",
            risk: Level::Low,
            risk_note: "Faible : l’historique du Moniteur de fiabilité perd le détail technique de ces erreurs.",
        },
        _ => SpotInfo { title: "Fichiers temporaires", advice: "Vider ce dossier.", risk: Level::Low, risk_note: safe },
    }
}

fn spot_check(spot: &Spot, is_admin: bool) -> Check {
    let info = spot_info(spot.id);
    let check = Check::new(M, format!("clean-{}", spot.id), CLEAN, info.title);
    let dirs = spot.dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join("\n");
    if spot.admin && spot.denied && !is_admin {
        return check
            .finding(format!("Taille inconnue : lecture réservée à l’administrateur.\n{dirs}"))
            .advice("Relancer l’application en administrateur pour mesurer et nettoyer ce dossier.");
    }
    let finding = format!("{} dans {} fichier(s)\n{dirs}", gib(spot.bytes), spot.files);
    if spot.bytes < 50 * MIB {
        return check.finding(finding).status(Status::Optimal);
    }
    check
        .finding(finding)
        .advice(info.advice)
        .status(if spot.bytes > GIB { Status::Recommended } else { Status::Optional })
        .risk(info.risk, format!("{} Suppression définitive (pas de corbeille).", info.risk_note))
        .impact(
            if spot.bytes > 5 * GIB { Level::High } else if spot.bytes > GIB { Level::Medium } else { Level::Low },
            format!("Libère environ {}.", gib(spot.bytes)),
        )
        .admin(spot.admin)
        .action(Action::Clean(Cleanup { dirs: spot.dirs.clone(), min_age_hours: spot.min_age_hours, recycle_bin: false }))
}

fn space(facts: &Facts) -> Vec<Check> {
    let mut out = Vec::new();
    for v in facts.volumes.iter().filter(|v| v.size > 0) {
        let pct = v.free * 100 / v.size;
        let system = facts.system_drive.as_deref().is_some_and(|d| v.id.eq_ignore_ascii_case(d));
        let check = Check::new(M, format!("free-space-{}", v.id.trim_end_matches(':')), SPACE, format!("Espace libre sur {}", v.id))
            .finding(format!("{} libres sur {} ({pct} %)", gib(v.free), gib(v.size)));
        let low = pct < 15 || v.free < 20 * GIB;
        out.push(if !low {
            check.status(Status::Optimal)
        } else {
            let critical = pct < 5 || v.free < 5 * GIB;
            check
                .status(if critical && system { Status::Problem } else if system { Status::Recommended } else { Status::Optional })
                .advice("Nettoyer les fichiers proposés ci-dessous, vider les Téléchargements, désinstaller les jeux auxquels tu ne joues plus (ils se réinstallent depuis Steam/Epic).")
                .risk(Level::Low, "Aucun : ouverture des paramètres de stockage.")
                .impact(
                    if system { Level::High } else { Level::Medium },
                    "Un disque presque plein ralentit Windows, empêche les mises à jour et dégrade les performances des SSD.",
                )
                .open("ms-settings:storagesense")
        });
    }
    out
}

pub fn checks(reg: &impl RegRead, facts: &Facts) -> Vec<Check> {
    let storage = &facts.storage;
    let mut out = space(facts);
    out.extend(storage.spots.iter().filter(|s| !s.dirs.is_empty()).map(|s| spot_check(s, facts.is_admin)));

    let bin = Check::new(M, "recycle-bin", CLEAN, "Corbeille").finding(format!("{} dans la corbeille.", gib(storage.recycle_bin)));
    out.push(if storage.recycle_bin < 50 * MIB {
        bin.status(Status::Optimal)
    } else {
        bin.status(if storage.recycle_bin > GIB { Status::Recommended } else { Status::Optional })
            .advice("Vider la corbeille de tous les disques.")
            .risk(Level::Medium, "Modéré : les fichiers de la corbeille ne pourront plus être restaurés. Jette un œil avant !")
            .impact(if storage.recycle_bin > 5 * GIB { Level::High } else { Level::Medium }, format!("Libère environ {}.", gib(storage.recycle_bin)))
            .action(Action::Clean(Cleanup { dirs: Vec::new(), min_age_hours: 0, recycle_bin: true }))
    });

    if let Some((dir, bytes)) = storage.downloads.as_ref().filter(|(_, b)| *b > 2 * GIB) {
        out.push(
            Check::new(M, "downloads", BIG, "Dossier Téléchargements volumineux")
                .finding(format!("{} dans {}", gib(*bytes), dir.display()))
                .status(Status::Manual)
                .advice("Trier les Téléchargements : les installateurs déjà utilisés (.exe, .msi, .zip) peuvent généralement être supprimés.")
                .risk(Level::Low, "Aucun : l’application ne supprime rien ici, c’est toi qui choisis.")
                .impact(if *bytes > 10 * GIB { Level::Medium } else { Level::Low }, format!("Jusqu’à {} récupérables.", gib(*bytes)))
                .open(dir.display().to_string()),
        );
    }
    if storage.windows_old {
        out.push(
            Check::new(M, "windows-old", BIG, "Ancienne installation de Windows (Windows.old)")
                .finding("Le dossier C:\\Windows.old est présent (généralement 10 à 30 Go).")
                .status(Status::Optional)
                .advice("Si la dernière mise à niveau fonctionne bien, supprimer « Installation(s) précédente(s) de Windows » dans Stockage > Fichiers temporaires.")
                .risk(Level::Medium, "Modéré : il ne sera plus possible de revenir à la version précédente de Windows.")
                .impact(Level::High, "Élevé : libère souvent plus de 10 Go.")
                .open("ms-settings:storagesense"),
        );
    }
    if storage.hiberfil > 0 || storage.pagefile > 0 {
        out.push(
            Check::new(M, "system-files", BIG, "Fichiers système (veille prolongée, fichier d’échange)")
                .finding(format!("hiberfil.sys : {}\npagefile.sys : {}", gib(storage.hiberfil), gib(storage.pagefile)))
                .advice("Ces fichiers sont nécessaires : ne pas les supprimer. hiberfil.sys disparaît si la veille prolongée et le démarrage rapide sont désactivés (« powercfg /h off »)."),
        );
    }
    out.push(
        Tweak {
            id: "storage-sense",
            module: M,
            category: SPACE,
            title: "Assistant de stockage (nettoyage automatique)",
            advice: "Activer l’Assistant de stockage : Windows vide automatiquement les fichiers temporaires quand l’espace devient faible.",
            status: Status::Optional,
            risk: Level::Low,
            risk_note: "Faible : par défaut il ne touche ni aux Téléchargements ni aux fichiers récents de la corbeille (réglable dans Paramètres).",
            impact: Level::Low,
            impact_note: "Faible : évite que le disque se remplisse avec le temps.",
            restart: None,
            values: vec![(Hive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\StorageSense\Parameters\StoragePolicy", "01", Some(dword(0)), dword(1))],
        }
        .check(reg),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::Volume;
    use crate::registry::fake::Fake;
    use std::path::PathBuf;

    #[test]
    fn sizes_drive_cleanup_status_and_admin_unknowns() {
        let spot = |id, bytes, admin, denied| Spot { id, dirs: vec![PathBuf::from("x")], min_age_hours: 24, admin, bytes, files: 3, denied };
        let big = spot_check(&spot("temp-user", 2 * GIB, false, false), false);
        assert_eq!(big.status, Status::Recommended);
        assert!(big.applicable() && !big.reversible());
        assert_eq!(spot_check(&spot("crash-dumps", MIB, false, false), false).status, Status::Optimal);
        let hidden = spot_check(&spot("temp-windows", 0, true, true), false);
        assert_eq!(hidden.status, Status::Info);
        assert!(hidden.action.is_none());
    }

    #[test]
    fn low_system_drive_space_is_a_problem() {
        let mut facts = Facts::default();
        facts.system_drive = Some("C:".into());
        facts.volumes = vec![Volume { id: "C:".into(), free: 3 * GIB, size: 500 * GIB }];
        let checks = checks(&Fake::default(), &facts);
        assert_eq!(checks.iter().find(|c| c.id == "free-space-C").unwrap().status, Status::Problem);
    }
}
