use crate::checks::{dword, Check, Level, Module, Status, Tweak};
use crate::facts::{gib, memory_kind, Facts, Gpu};
use crate::registry::Hive;
use std::collections::BTreeSet;

const M: Module = Module::Hardware;
const MEMORY: &str = "Mémoire vive";
const DISPLAY: &str = "Écran et carte graphique";
const SYSTEM: &str = "Carte mère, pilotes et disques";

/// Rated speed (MT/s) read from a memory part number, e.g. "KF564C32-16" → 6400, "CMK32GX5M2B6000C30" → 6000.
pub fn rated_speed(part: &str) -> Option<u32> {
    let part = part.trim().to_uppercase();
    if let Some(rest) = part.strip_prefix("KF5").or_else(|| part.strip_prefix("KF4")) {
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if digits.len() == 2 {
            return digits.parse::<u32>().ok().map(|v| v * 100);
        }
    }
    let bytes = part.as_bytes();
    (0..bytes.len().saturating_sub(3))
        .filter(|&i| bytes[i..i + 4].iter().all(u8::is_ascii_digit))
        .filter(|&i| (i == 0 || !bytes[i - 1].is_ascii_digit()) && bytes.get(i + 4).is_none_or(|b| !b.is_ascii_digit()))
        .filter_map(|i| part[i..i + 4].parse::<u32>().ok())
        .find(|v| (2133..=9600).contains(v))
}

fn memory(facts: &Facts) -> Vec<Check> {
    let mut out = Vec::new();
    let sticks = &facts.memory;
    if sticks.is_empty() {
        return out;
    }
    let ddr = memory_kind(sticks[0].kind);
    let running = sticks.iter().map(|m| if m.configured > 0 { m.configured } else { m.speed }).min().unwrap_or(0);
    let rated = sticks.iter().filter_map(|m| rated_speed(&m.part)).min();
    let listing = sticks
        .iter()
        .map(|m| format!("{} : {} {} {} — {} ({} MT/s)", m.slot, gib(m.capacity), ddr, m.part.trim(), m.bank, m.configured))
        .collect::<Vec<_>>()
        .join("\n");

    let xmp = Check::new(M, "memory-xmp", MEMORY, "Vitesse de la RAM (profil XMP / EXPO)");
    out.push(match rated {
        Some(rated) if running > 0 && running + 200 < rated => xmp
            .finding(format!("Fonctionne à {running} MT/s alors que les barrettes sont prévues pour {rated} MT/s.\n{listing}"))
            .status(Status::Recommended)
            .advice("Activer le profil XMP (Intel) ou EXPO (AMD) dans le BIOS. Sur ASUS : AI Tweaker > Ai Overclock Tuner > EXPO/XMP I.")
            .risk(Level::Medium, "Modéré : le premier démarrage peut être long (entraînement mémoire). En cas d’instabilité, revenir à « Auto » ou réduire d’un cran.")
            .impact(Level::High, "Élevé : +5 à 15 % de FPS dans les jeux sensibles à la mémoire, meilleurs 1 % low."),
        Some(rated) => xmp.finding(format!("{running} MT/s pour {rated} MT/s prévus.\n{listing}")).status(Status::Optimal),
        None => xmp.finding(format!("Vitesse actuelle : {running} MT/s (vitesse prévue non reconnue).\n{listing}")),
    });

    let channels: BTreeSet<&str> = sticks.iter().map(|m| m.bank.trim()).filter(|b| !b.is_empty()).collect();
    let channel = Check::new(M, "memory-channels", MEMORY, "Mode double canal");
    out.push(if sticks.len() == 1 {
        channel
            .finding("Une seule barrette installée : la mémoire fonctionne en simple canal.")
            .status(Status::Recommended)
            .advice("Ajouter une barrette identique (ou passer à un kit de 2) pour doubler la bande passante.")
            .risk(Level::Low, "Aucun : achat de matériel.")
            .impact(Level::High, "Élevé : jusqu’à 20-30 % de FPS en plus avec un processeur graphique intégré ou dans les jeux limités par le CPU.")
    } else if channels.len() == 1 && sticks.len() == 2 {
        channel
            .finding(format!("Les deux barrettes sont sur le même canal ({}).", channels.iter().next().unwrap_or(&"?")))
            .status(Status::Recommended)
            .advice("Déplacer les barrettes dans les emplacements recommandés par le manuel de la carte mère (généralement A2 et B2, les 2e et 4e en partant du processeur).")
            .risk(Level::Low, "Faible : manipulation PC éteint et débranché.")
            .impact(Level::High, "Élevé : double la bande passante mémoire.")
    } else if channels.len() >= 2 {
        channel.finding(format!("Barrettes réparties sur : {}.", channels.into_iter().collect::<Vec<_>>().join(", "))).status(Status::Optimal)
    } else {
        channel.finding("Répartition des canaux non indiquée par le BIOS.")
    });

    let parts: BTreeSet<String> = sticks.iter().map(|m| m.part.trim().to_uppercase()).collect();
    let sizes: BTreeSet<u64> = sticks.iter().map(|m| m.capacity).collect();
    if parts.len() > 1 || sizes.len() > 1 {
        out.push(
            Check::new(M, "memory-mixed", MEMORY, "Barrettes de modèles différents")
                .finding(listing.clone())
                .status(Status::Manual)
                .advice("Mélanger des kits fonctionne souvent à vitesse réduite et provoque parfois des instabilités : idéalement, utiliser un kit unique.")
                .risk(Level::Low, "Aucun.")
                .impact(Level::Medium, "Modéré : stabilité et vitesse mémoire."),
        );
    }
    let total: u64 = sticks.iter().map(|m| m.capacity).sum();
    if total > 0 && total < 15 * 1024 * 1024 * 1024 {
        out.push(
            Check::new(M, "memory-size", MEMORY, "Quantité de mémoire")
                .finding(format!("{} installés.", gib(total)))
                .status(Status::Optional)
                .advice("16 Go est le minimum confortable pour jouer en 2025, 32 Go pour jouer en streamant ou avec beaucoup d’onglets.")
                .risk(Level::Low, "Aucun : achat de matériel.")
                .impact(Level::Medium, "Modéré : moins de saccades quand la mémoire est pleine."),
        );
    }
    out
}

fn real_gpus(facts: &Facts) -> Vec<&Gpu> {
    facts.gpus.iter().filter(|g| !g.is_virtual()).collect()
}

fn display(facts: &Facts) -> Vec<Check> {
    let mut out = Vec::new();
    let gpus = real_gpus(facts);
    for (i, gpu) in gpus.iter().enumerate().filter(|(_, g)| g.drives_display()) {
        let check = Check::new(M, format!("refresh-{i}"), DISPLAY, format!("Fréquence de l’écran sur {}", gpu.name));
        out.push(if gpu.max_refresh > gpu.current_refresh && gpu.current_refresh > 0 {
            check
                .finding(format!("{}×{} à {} Hz ; l’écran accepte jusqu’à {} Hz.", gpu.width, gpu.height, gpu.current_refresh, gpu.max_refresh))
                .status(Status::Recommended)
                .advice("Paramètres > Affichage > Affichage avancé > choisir la fréquence la plus élevée. Si elle n’apparaît pas, vérifier le câble (DisplayPort ou HDMI 2.1).")
                .risk(Level::Low, "Faible : l’écran clignote un instant ; Windows revient à l’ancienne valeur si l’image ne s’affiche pas.")
                .impact(Level::High, "Élevé : image plus fluide et latence réduite.")
                .open("ms-settings:display-advanced")
        } else {
            let max = if gpu.max_refresh > 0 { format!(" (maximum détecté : {} Hz)", gpu.max_refresh) } else { String::new() };
            check
                .finding(format!("{}×{} à {} Hz{max}.", gpu.width, gpu.height, gpu.current_refresh))
                .status(Status::Optimal)
        });
    }
    let has_discrete = gpus.iter().any(|g| !g.is_integrated());
    if has_discrete && !facts.laptop {
        let on_igpu: Vec<&&Gpu> = gpus.iter().filter(|g| g.is_integrated() && g.drives_display()).collect();
        if !on_igpu.is_empty() {
            out.push(
                Check::new(M, "monitor-on-motherboard", DISPLAY, "Écran branché sur la carte mère")
                    .finding(format!(
                        "{} affiche une image ({}×{}) alors qu’une carte graphique dédiée est installée.",
                        on_igpu[0].name, on_igpu[0].width, on_igpu[0].height
                    ))
                    .status(Status::Manual)
                    .advice("Brancher tous les écrans de jeu sur les sorties de la carte graphique (en bas du boîtier), pas sur celles de la carte mère. Un écran secondaire sur la carte mère est acceptable, mais un jeu lancé dessus sera rendu par le processeur graphique intégré.")
                    .risk(Level::Low, "Aucun : changement de câble.")
                    .impact(Level::High, "Élevé si l’écran principal est concerné : les jeux tournent alors sur la puce intégrée.")
                    .open("ms-settings:display"),
            );
        }
        if gpus.len() > 1 {
            out.push(
                Check::new(M, "gpu-preference", DISPLAY, "Plusieurs processeurs graphiques")
                    .finding(gpus.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(", "))
                    .status(Status::Manual)
                    .advice("Dans Paramètres > Affichage > Graphiques, régler tes jeux sur « Hautes performances » pour qu’ils utilisent la carte dédiée.")
                    .risk(Level::Low, "Aucun.")
                    .impact(Level::Medium, "Modéré : évite qu’un jeu démarre sur la puce intégrée.")
                    .open("ms-settings:display-advancedgraphics"),
            );
        }
    }
    for (i, gpu) in gpus.iter().enumerate().filter(|(_, g)| !g.is_integrated()) {
        if let (Some(w), Some(max_w)) = (gpu.link_width, gpu.max_link_width) {
            let gen = gpu.link_gen.map(|g| format!(" PCIe {g}.0")).unwrap_or_default();
            let check = Check::new(M, format!("pcie-{i}"), DISPLAY, format!("Liaison PCIe de {}", gpu.name));
            out.push(if w > 0 && w < max_w {
                check
                    .finding(format!("La carte fonctionne en{gen} x{w} au lieu de x{max_w}."))
                    .status(Status::Recommended)
                    .advice("Vérifier que la carte est dans le premier emplacement PCIe x16 (le plus proche du processeur) et bien enfoncée ; un SSD M.2 ou une autre carte peut aussi partager des lignes (voir le manuel). Remarque : certaines cartes réduisent la liaison au repos.")
                    .risk(Level::Low, "Faible : manipulation PC éteint et débranché.")
                    .impact(Level::Medium, "Modéré : jusqu’à 5-10 % de performances en moins selon les jeux.")
            } else {
                check.finding(format!("Liaison{gen} x{w} (maximum x{max_w}).")).status(Status::Optimal)
            });
        }
    }
    for (i, gpu) in gpus.iter().enumerate() {
        let name = gpu.name.to_lowercase();
        if name.contains("basic display") || name.contains("affichage de base") {
            out.push(
                Check::new(M, format!("gpu-basic-driver-{i}"), DISPLAY, "Pilote graphique générique de Microsoft")
                    .finding(format!("{} : aucun pilote de carte graphique installé.", gpu.name))
                    .status(Status::Problem)
                    .advice("Installer le pilote du fabricant (NVIDIA, AMD ou Intel).")
                    .risk(Level::Low, "Aucun.")
                    .impact(Level::High, "Élevé : sans pilote, pas d’accélération 3D ni de fréquence élevée.")
                    .open("https://www.nvidia.com/fr-fr/drivers/"),
            );
            continue;
        }
        if let Some(age) = gpu.driver_age_days {
            let url = if name.contains("nvidia") {
                "https://www.nvidia.com/fr-fr/geforce/drivers/"
            } else if name.contains("intel") {
                "https://www.intel.fr/content/www/fr/fr/support/detect.html"
            } else {
                "https://www.amd.com/fr/support/download/drivers.html"
            };
            let check = Check::new(M, format!("gpu-driver-{i}"), DISPLAY, format!("Pilote de {}", gpu.name))
                .finding(format!("Version {} — publiée il y a {age} jours.", gpu.driver_version));
            out.push(if age > 180 && !gpu.is_integrated() {
                check
                    .status(Status::Recommended)
                    .advice("Installer le dernier pilote depuis le site du fabricant.")
                    .risk(Level::Low, "Faible : un nouveau pilote peut rarement introduire un bug ; l’ancien reste téléchargeable.")
                    .impact(Level::Medium, "Modéré : optimisations pour les jeux récents et corrections de plantages.")
                    .open(url)
            } else {
                check.status(Status::Optimal)
            });
        }
    }
    out
}

fn system(facts: &Facts) -> Vec<Check> {
    let mut out = Vec::new();
    if let Some(bios) = &facts.bios {
        let check = Check::new(M, "bios", SYSTEM, "Version du BIOS / UEFI").finding(format!(
            "{} — version {}{}",
            bios.board,
            bios.version,
            bios.age_days.map(|d| format!(", datée d’il y a {d} jours")).unwrap_or_default()
        ));
        out.push(if bios.age_days.is_some_and(|d| d > 365) {
            check
                .status(Status::Optional)
                .advice("Consulter la page support de la carte mère : les mises à jour BIOS corrigent souvent la stabilité mémoire, la compatibilité des processeurs et des failles de sécurité.")
                .risk(Level::Medium, "Modéré : ne jamais couper le courant pendant la mise à jour ; les réglages du BIOS (XMP/EXPO…) seront réinitialisés.")
                .impact(Level::Medium, "Modéré : stabilité et compatibilité.")
        } else {
            check.status(Status::Optimal)
        });
    }
    let errors: Vec<_> = facts.device_errors.iter().filter(|d| d.code != 22).collect();
    let devices = Check::new(M, "device-errors", SYSTEM, "Périphériques en erreur dans le Gestionnaire de périphériques");
    out.push(if errors.is_empty() {
        devices.finding("Aucun périphérique en erreur.").status(Status::Optimal)
    } else {
        devices
            .finding(errors.iter().map(|d| format!("{} ({}) — code {}", d.name, d.class, d.code)).collect::<Vec<_>>().join("\n"))
            .status(Status::Problem)
            .advice("Installer les pilotes manquants depuis la page support de la carte mère (chipset, réseau, audio, Bluetooth) ou du fabricant du périphérique. Code 28 = pilote absent, code 43 = périphérique signalé défaillant.")
            .risk(Level::Low, "Aucun.")
            .impact(Level::Medium, "Modéré : un composant ne fonctionne pas ou mal.")
            .open("devmgmt.msc")
    });
    if let Some(disk) = facts.system_disk() {
        let check = Check::new(M, "system-disk-type", SYSTEM, "Type du disque système").finding(format!("{} ({}, {})", disk.name, disk.media, disk.bus));
        out.push(if disk.media == "HDD" {
            check
                .status(Status::Recommended)
                .advice("Installer Windows sur un SSD (idéalement NVMe) : c’est l’amélioration la plus visible sur un PC lent.")
                .risk(Level::Low, "Aucun : achat de matériel.")
                .impact(Level::High, "Élevé : démarrage et chargements plusieurs fois plus rapides.")
        } else {
            check.status(Status::Optimal)
        });
    }
    out
}

pub fn checks(reg: &impl crate::registry::RegRead, facts: &Facts) -> Vec<Check> {
    let mut out = memory(facts);
    out.extend(display(facts));
    out.extend(system(facts));
    if facts.has_ssd() {
        out.push(
            Tweak {
                id: "trim",
                module: M,
                category: SYSTEM,
                title: "TRIM des SSD",
                advice: "Réactiver le TRIM pour que les SSD gardent leurs performances en écriture.",
                status: Status::Recommended,
                risk: Level::Low,
                risk_note: "Aucun : comportement par défaut de Windows.",
                impact: Level::Medium,
                impact_note: "Modéré : évite la baisse progressive des performances des SSD.",
                restart: None,
                values: vec![(Hive::Hklm, r"SYSTEM\CurrentControlSet\Control\FileSystem", "DisableDeleteNotify", Some(dword(0)), dword(0))],
            }
            .check(reg),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::Memory;
    use crate::registry::fake::Fake;

    #[test]
    fn parses_rated_speed_from_part_numbers() {
        assert_eq!(rated_speed("KF564C32-16"), Some(6400));
        assert_eq!(rated_speed("KF432C16BB/8"), Some(3200));
        assert_eq!(rated_speed("CMK32GX5M2B6000C30"), Some(6000));
        assert_eq!(rated_speed("F5-6000J3038F16G"), Some(6000));
        assert_eq!(rated_speed("M378A1K43CB2-CTD"), None);
    }

    #[test]
    fn flags_ram_below_rated_speed_and_same_channel() {
        let stick = |bank: &str| Memory {
            capacity: 16 << 30,
            speed: 4800,
            configured: 4800,
            kind: 34,
            slot: "DIMM".into(),
            bank: bank.into(),
            part: "KF564C32-16".into(),
        };
        let mut facts = Facts::default();
        facts.memory = vec![stick("CHANNEL A"), stick("CHANNEL A")];
        let checks = checks(&Fake::default(), &facts);
        let status = |id: &str| checks.iter().find(|c| c.id == id).unwrap().status;
        assert_eq!(status("memory-xmp"), Status::Recommended);
        assert_eq!(status("memory-channels"), Status::Recommended);
    }
}
