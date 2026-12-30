use super::yes_no;
use crate::checks::{dword, Action, Check, Level, Module, RegChange, Status, Tweak};
use crate::facts::Facts;
use crate::registry::{show, Hive, RegRead, Val};

const M: Module = Module::Security;
const PROTECTION: &str = "Protection contre les menaces";
const UPDATES: &str = "Mises à jour";
const DEVICE: &str = "Démarrage et chiffrement";
const ACCOUNTS: &str = "Comptes et accès";
const HABITS: &str = "Bonnes pratiques";

const SYSTEM_POLICIES: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System";

fn antivirus(facts: &Facts) -> Vec<Check> {
    let sec = &facts.security;
    let mut out = Vec::new();
    let title = "Antivirus actif";
    if sec.antivirus.is_empty() && sec.defender.is_none() {
        out.push(Check::new(M, "antivirus", PROTECTION, title).finding("État de l’antivirus illisible."));
        return out;
    }
    let active: Vec<_> = sec.antivirus.iter().filter(|a| a.enabled).collect();
    let list = sec
        .antivirus
        .iter()
        .map(|a| format!("{} : {}{}", a.name, if a.enabled { "actif" } else { "inactif" }, if a.up_to_date { "" } else { ", définitions périmées" }))
        .collect::<Vec<_>>()
        .join("\n");
    let check = Check::new(M, "antivirus", PROTECTION, title).finding(list);
    out.push(if active.is_empty() {
        check
            .status(Status::Problem)
            .advice("Aucun antivirus n’est actif : réactive Microsoft Defender (Sécurité Windows > Protection contre les virus et menaces).")
            .risk(Level::Low, "Aucun : réactiver la protection n’a pas d’effet indésirable.")
            .impact(Level::High, "Élevé : sans antivirus, le PC est exposé aux logiciels malveillants.")
            .open("windowsdefender://threat")
    } else if active.iter().any(|a| !a.up_to_date) {
        check
            .status(Status::Problem)
            .advice("Mettre à jour les définitions de l’antivirus.")
            .risk(Level::Low, "Aucun.")
            .impact(Level::High, "Élevé : un antivirus non à jour ne reconnaît pas les menaces récentes.")
            .open("windowsdefender://threat")
    } else {
        check.status(Status::Optimal)
    });

    if let Some(d) = sec.defender.as_ref().filter(|d| d.running && d.mode.eq_ignore_ascii_case("Normal")) {
        let rt = Check::new(M, "defender-realtime", PROTECTION, "Protection en temps réel de Microsoft Defender")
            .finding(format!("Temps réel : {} ; définitions vieilles de {} jour(s)", yes_no(Some(d.real_time)), d.signature_age_days));
        out.push(if !d.real_time {
            rt.status(Status::Problem)
                .advice("Réactiver la protection en temps réel.")
                .risk(Level::Low, "Aucun.")
                .impact(Level::High, "Élevé : les fichiers ne sont plus analysés à l’ouverture.")
                .open("windowsdefender://threatsettings")
        } else if d.signature_age_days > 3 {
            rt.status(Status::Recommended)
                .advice("Lancer une mise à jour des définitions dans Sécurité Windows ou Windows Update.")
                .risk(Level::Low, "Aucun.")
                .impact(Level::Medium, "Modéré : protection moins efficace contre les menaces récentes.")
                .open("windowsdefender://threat")
        } else {
            rt.status(Status::Optimal)
        });
        let tamper = Check::new(M, "tamper-protection", PROTECTION, "Protection contre les falsifications")
            .finding(format!("Active : {}", yes_no(Some(d.tamper_protected))));
        out.push(if d.tamper_protected {
            tamper.status(Status::Optimal)
        } else {
            tamper
                .status(Status::Manual)
                .advice("Activer « Protection contre les falsifications » dans Sécurité Windows > Paramètres de protection.")
                .risk(Level::Low, "Faible : certains outils d’optimisation ne pourront plus modifier Defender (c’est le but).")
                .impact(Level::Medium, "Modéré : empêche un logiciel malveillant de désactiver l’antivirus.")
                .open("windowsdefender://threatsettings")
        });
    }
    out
}

fn firewall(facts: &Facts) -> Option<Check> {
    let profiles = &facts.security.firewall;
    if profiles.is_empty() {
        return None;
    }
    let off: Vec<&str> = profiles.iter().filter(|p| !p.enabled).map(|p| p.name.as_str()).collect();
    let check = Check::new(M, "firewall", PROTECTION, "Pare-feu Windows").finding(
        profiles
            .iter()
            .map(|p| format!("{} : {}", p.name, if p.enabled { "actif" } else { "désactivé" }))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    Some(if off.is_empty() {
        check.status(Status::Optimal)
    } else {
        check
            .status(Status::Problem)
            .advice(format!("Réactiver le pare-feu pour : {}.", off.join(", ")))
            .risk(Level::Low, "Faible : un jeu ou un serveur local peut demander une autorisation la première fois.")
            .impact(Level::High, "Élevé : le PC accepte les connexions entrantes non sollicitées, surtout sur les réseaux publics.")
            .open("windowsdefender://network")
    })
}

fn updates(facts: &Facts) -> Vec<Check> {
    let mut out = Vec::new();
    if let Some(days) = facts.security.last_update_days {
        let check = Check::new(M, "windows-update", UPDATES, "Dernière mise à jour Windows installée")
            .finding(format!("Il y a {days} jour(s)."));
        out.push(if days > 45 {
            check
                .status(Status::Recommended)
                .advice("Lancer Windows Update et installer les mises à jour en attente.")
                .risk(Level::Low, "Faible : redémarrage nécessaire ; une mise à jour peut rarement poser problème (désinstallable).")
                .impact(Level::High, "Élevé : les failles corrigées depuis restent ouvertes.")
                .open("ms-settings:windowsupdate")
        } else {
            check.status(Status::Optimal)
        });
    }
    if (1..19045).contains(&facts.build()) {
        out.push(
            Check::new(M, "windows-version", UPDATES, "Version de Windows ancienne")
                .finding(format!("Build {}.", facts.build()))
                .status(Status::Recommended)
                .advice("Mettre Windows à jour vers une version encore prise en charge.")
                .risk(Level::Low, "Faible : prévoir une sauvegarde avant une mise à niveau majeure.")
                .impact(Level::High, "Élevé : une version non prise en charge ne reçoit plus de correctifs de sécurité.")
                .open("ms-settings:windowsupdate"),
        );
    }
    out
}

fn device(reg: &impl RegRead, facts: &Facts) -> Vec<Check> {
    let mut out = Vec::new();
    let secure_boot = reg.get(Hive::Hklm, r"SYSTEM\CurrentControlSet\Control\SecureBoot\State", "UEFISecureBootEnabled");
    let sb = Check::new(M, "secure-boot", DEVICE, "Démarrage sécurisé (Secure Boot)");
    out.push(match secure_boot {
        Some(Val::Dword(1)) => sb.finding("Activé.").status(Status::Optimal),
        Some(_) => sb
            .finding("Désactivé dans l’UEFI.")
            .status(Status::Manual)
            .advice("Activer Secure Boot dans le BIOS/UEFI (section Boot ou Security). Plusieurs anti-triche récents l’exigent (Valorant, Battlefield 6, Call of Duty…).")
            .risk(Level::Medium, "Modéré : Windows doit être installé en mode UEFI (disque GPT, CSM désactivé), sinon le PC ne démarre plus avant de remettre le réglage.")
            .impact(Level::Medium, "Modéré : bloque les rootkits de démarrage ; requis par certains jeux."),
        None => sb.finding("Non disponible : PC démarré en mode BIOS hérité (Legacy/CSM)."),
    });
    if let Some(tpm) = &facts.security.tpm {
        let check = Check::new(M, "tpm", DEVICE, "Puce de sécurité TPM");
        out.push(if tpm.present {
            check
                .finding(format!("TPM {} détecté.", if tpm.version.is_empty() { "?" } else { &tpm.version }))
                .status(Status::Optimal)
        } else {
            check
                .finding("Aucun TPM visible par Windows.")
                .status(Status::Manual)
                .advice("Activer le TPM logiciel du processeur dans le BIOS : « fTPM » (AMD) ou « PTT » (Intel).")
                .risk(Level::Low, "Faible : simple option du BIOS.")
                .impact(Level::Medium, "Modéré : requis par Windows 11, BitLocker et certains anti-triche.")
        });
    }
    if let Some(state) = facts.security.bitlocker {
        let drive = facts.system_drive.as_deref().unwrap_or("C:");
        let check = Check::new(M, "bitlocker", DEVICE, "Chiffrement du disque système (BitLocker)");
        out.push(match state {
            1 => check.finding(format!("{drive} est chiffré.")).status(Status::Optimal).advice(
                "Vérifie que ta clé de récupération est sauvegardée (compte Microsoft : account.microsoft.com/devices/recoverykey).",
            ),
            3 | 4 => check.finding(format!("{drive} : chiffrement ou déchiffrement en cours.")),
            _ => check
                .finding(format!("{drive} n’est pas chiffré."))
                .status(if facts.laptop { Status::Recommended } else { Status::Optional })
                .advice("Activer le chiffrement de l’appareil ou BitLocker, après avoir sauvegardé la clé de récupération.")
                .risk(Level::Medium, "Modéré : sans la clé de récupération, les données sont perdues en cas de changement de carte mère ou de mise à jour du BIOS.")
                .impact(
                    if facts.laptop { Level::High } else { Level::Medium },
                    "Protège tes fichiers en cas de vol du PC ou du disque.",
                )
                .open("ms-settings:deviceencryption"),
        });
    }
    let hvci = Check::new(M, "security-hvci", DEVICE, "Intégrité de la mémoire (isolation du noyau)")
        .finding(format!("Active : {}", yes_no(facts.hvci_running)));
    out.push(match facts.hvci_running {
        Some(true) => hvci.status(Status::Optimal),
        Some(false) => hvci
            .status(Status::Optional)
            .advice("Activer l’intégrité de la mémoire dans Sécurité Windows > Sécurité de l’appareil > Isolation du noyau. C’est un compromis : le module Jeu propose l’inverse pour quelques % de FPS.")
            .risk(Level::Medium, "Modéré : quelques pilotes anciens peuvent être incompatibles ; légère baisse de performances en jeu.")
            .impact(Level::Medium, "Modéré : empêche des pilotes malveillants de s’exécuter dans le noyau.")
            .open("windowsdefender://coreisolation"),
        None => hvci,
    });
    out
}

/// Only "never notify" (0) is flagged: stricter levels chosen by the user are left alone.
fn uac_prompt(reg: &impl RegRead) -> Check {
    let current = reg.get(Hive::Hklm, SYSTEM_POLICIES, "ConsentPromptBehaviorAdmin");
    let check = Check::new(M, "uac-prompt", ACCOUNTS, "Niveau de notification de l’UAC")
        .finding(format!("ConsentPromptBehaviorAdmin = {}", show(&current)));
    if current != Some(dword(0)) {
        return check.status(Status::Optimal);
    }
    check
        .status(Status::Recommended)
        .advice("Revenir au niveau par défaut : m’avertir quand des applications tentent de modifier l’ordinateur.")
        .risk(Level::Low, "Faible : quelques confirmations supplémentaires.")
        .impact(Level::Medium, "Modéré : « Ne jamais m’avertir » laisse les programmes obtenir les droits administrateur en silence.")
        .action(Action::Registry(vec![RegChange {
            hive: Hive::Hklm,
            path: SYSTEM_POLICIES.into(),
            name: "ConsentPromptBehaviorAdmin".into(),
            before: current,
            after: Some(dword(5)),
        }]))
}

fn accounts(reg: &impl RegRead, facts: &Facts) -> Vec<Check> {
    let mut out = vec![
        Tweak {
            id: "uac",
            module: M,
            category: ACCOUNTS,
            title: "Contrôle de compte d’utilisateur (UAC)",
            advice: "Réactiver l’UAC : les programmes ne reçoivent les droits administrateur qu’après ton accord.",
            status: Status::Problem,
            risk: Level::Low,
            risk_note: "Faible : une confirmation apparaît quand un programme demande les droits administrateur.",
            impact: Level::High,
            impact_note: "Élevé : sans UAC, tout programme lancé peut modifier le système.",
            restart: Some("Redémarrage"),
            values: vec![(Hive::Hklm, SYSTEM_POLICIES, "EnableLUA", Some(dword(1)), dword(1))],
        }
        .check(reg),
        uac_prompt(reg),
        Tweak {
            id: "remote-desktop",
            module: M,
            category: ACCOUNTS,
            title: "Bureau à distance entrant",
            advice: "Désactiver les connexions Bureau à distance si tu ne t’en sers pas.",
            status: Status::Optional,
            risk: Level::Low,
            risk_note: "Faible : tu ne pourras plus prendre la main sur ce PC à distance via RDP (les outils type Parsec/TeamViewer ne sont pas concernés).",
            impact: Level::Medium,
            impact_note: "Modéré : RDP exposé est une cible fréquente d’attaques par mot de passe.",
            restart: None,
            values: vec![(Hive::Hklm, r"SYSTEM\CurrentControlSet\Control\Terminal Server", "fDenyTSConnections", Some(dword(1)), dword(1))],
        }
        .check(reg),
    ];
    if let Some(admin) = facts.security.admin_member {
        let check = Check::new(M, "daily-admin", ACCOUNTS, "Compte utilisé au quotidien")
            .finding(if admin { "Ton compte fait partie des administrateurs." } else { "Compte standard (non administrateur)." });
        out.push(if admin {
            check
                .status(Status::Optional)
                .advice("Pour plus de sécurité : crée un compte administrateur séparé et utilise un compte standard au quotidien.")
                .risk(Level::Low, "Faible : il faudra saisir le mot de passe administrateur pour installer des logiciels.")
                .impact(Level::Medium, "Modéré : un logiciel malveillant lancé par erreur aura beaucoup moins de pouvoir.")
                .open("ms-settings:otherusers")
        } else {
            check.status(Status::Optimal)
        });
    }
    if facts.security.guest_enabled == Some(true) {
        out.push(
            Check::new(M, "guest-account", ACCOUNTS, "Compte Invité activé")
                .finding("Le compte intégré « Invité » est activé.")
                .status(Status::Recommended)
                .advice("Désactiver le compte Invité (Gestion de l’ordinateur > Utilisateurs et groupes locaux).")
                .risk(Level::Low, "Faible.")
                .impact(Level::Medium, "Modéré : accès sans mot de passe au PC et à certains partages.")
                .open("compmgmt.msc"),
        );
    }
    let smb1 = reg.get(Hive::Hklm, r"SYSTEM\CurrentControlSet\Services\mrxsmb10", "Start");
    if let Some(start) = smb1.filter(|s| *s != dword(4)) {
        out.push(
            Check::new(M, "smb1", ACCOUNTS, "Protocole de partage SMBv1 installé")
                .finding(format!("Client SMBv1 : démarrage {}", super::service_start(&start)))
                .status(Status::Recommended)
                .advice("Décocher « Support de partage de fichiers SMB 1.0/CIFS » dans les fonctionnalités Windows.")
                .risk(Level::Low, "Faible : seuls de très vieux NAS ou box l’utilisent encore.")
                .impact(Level::High, "Élevé : protocole obsolète exploité par des rançongiciels (WannaCry).")
                .open("optionalfeatures.exe"),
        );
    }
    out
}

fn habits(reg: &impl RegRead) -> Vec<Check> {
    let mut out = vec![
        Tweak {
            id: "file-extensions",
            module: M,
            category: HABITS,
            title: "Afficher les extensions de fichiers",
            advice: "Afficher les extensions (.exe, .pdf…) dans l’Explorateur pour repérer les faux documents comme « facture.pdf.exe ».",
            status: Status::Recommended,
            risk: Level::Low,
            risk_note: "Faible : changement d’affichage uniquement.",
            impact: Level::Medium,
            impact_note: "Modéré : évite d’ouvrir un programme déguisé en document.",
            restart: Some("Réouvrir l’Explorateur"),
            values: vec![(Hive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "HideFileExt", Some(dword(1)), dword(0))],
        }
        .check(reg),
        Tweak {
            id: "autoplay",
            module: M,
            category: HABITS,
            title: "Exécution automatique des clés USB et disques (AutoPlay)",
            advice: "Désactiver l’exécution automatique : Windows ne propose plus d’action à l’insertion d’un support.",
            status: Status::Optional,
            risk: Level::Low,
            risk_note: "Faible : il faudra ouvrir la clé USB depuis l’Explorateur.",
            impact: Level::Low,
            impact_note: "Faible : réduit le risque avec des clés USB inconnues.",
            restart: None,
            values: vec![(Hive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Explorer\AutoplayHandlers", "DisableAutoplay", Some(dword(0)), dword(1))],
        }
        .check(reg),
    ];
    let smartscreen = reg.get(Hive::Hklm, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer", "SmartScreenEnabled");
    if matches!(&smartscreen, Some(Val::Str(s)) if s.eq_ignore_ascii_case("off")) {
        out.push(
            Check::new(M, "smartscreen", HABITS, "SmartScreen désactivé")
                .finding("SmartScreenEnabled = Off")
                .status(Status::Recommended)
                .advice("Réactiver « Vérifier les applications et les fichiers » dans Sécurité Windows > Contrôle des applications et du navigateur.")
                .risk(Level::Low, "Faible : un avertissement s’affiche avant d’ouvrir un programme peu connu.")
                .impact(Level::Medium, "Modéré : bloque de nombreux téléchargements malveillants.")
                .open("windowsdefender://appbrowser"),
        );
    }
    out
}

pub fn checks(reg: &impl RegRead, facts: &Facts) -> Vec<Check> {
    let mut out = antivirus(facts);
    out.extend(firewall(facts));
    out.extend(updates(facts));
    out.extend(device(reg, facts));
    out.extend(accounts(reg, facts));
    out.extend(habits(reg));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::{Antivirus, Defender, FirewallProfile};
    use crate::registry::fake::Fake;

    #[test]
    fn flags_disabled_protection_as_problems() {
        let mut facts = Facts::default();
        facts.security.antivirus = vec![Antivirus { name: "Defender".into(), enabled: false, up_to_date: true }];
        facts.security.defender = Some(Defender { running: true, mode: "Normal".into(), real_time: false, ..Default::default() });
        facts.security.firewall = vec![FirewallProfile { name: "Public".into(), enabled: false }];
        let reg = Fake::default().with(Hive::Hklm, SYSTEM_POLICIES, "EnableLUA", dword(0));
        let checks = checks(&reg, &facts);
        for id in ["antivirus", "defender-realtime", "firewall", "uac"] {
            let c = checks.iter().find(|c| c.id == id).unwrap();
            assert_eq!(c.status, Status::Problem, "{id}");
        }
        let uac = checks.iter().find(|c| c.id == "uac").unwrap();
        assert!(uac.applicable() && uac.reversible());
    }
}
