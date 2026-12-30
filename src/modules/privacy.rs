use super::{service_check, Service};
use crate::checks::{dword, Check, Level, Module, Status, Tweak};
use crate::registry::{Hive, RegRead, Val};
use std::time::{SystemTime, UNIX_EPOCH};

const M: Module = Module::Privacy;
const ADS: &str = "Publicités et suggestions";
const DATA: &str = "Données envoyées à Microsoft";
const APPS: &str = "Accès des applications";

const CDM: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";

/// Windows treats these "*Enabled" values as on when they are absent.
fn cdm_off(names: &[&'static str]) -> Vec<(Hive, &'static str, &'static str, Option<Val>, Val)> {
    names.iter().map(|n| (Hive::Hkcu, CDM, *n, Some(dword(1)), dword(0))).collect()
}

fn ad_tweaks() -> Vec<Tweak> {
    let simple = |id, title, advice, values| Tweak {
        id,
        module: M,
        category: ADS,
        title,
        advice,
        status: Status::Recommended,
        risk: Level::Low,
        risk_note: "Aucun : seules les suggestions et publicités disparaissent.",
        impact: Level::Low,
        impact_note: "Faible : moins de publicités et moins de données d’usage exploitées.",
        restart: None,
        values,
    };
    vec![
        simple(
            "advertising-id",
            "Identifiant de publicité",
            "Désactiver l’identifiant qui permet aux applications de te proposer des publicités ciblées.",
            vec![(Hive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", Some(dword(1)), dword(0))],
        ),
        simple(
            "tailored-experiences",
            "Expériences personnalisées",
            "Empêcher Microsoft d’utiliser tes données de diagnostic pour des conseils et publicités personnalisés.",
            vec![(
                Hive::Hkcu,
                r"Software\Microsoft\Windows\CurrentVersion\Privacy",
                "TailoredExperiencesWithDiagnosticDataEnabled",
                Some(dword(1)),
                dword(0),
            )],
        ),
        simple(
            "start-suggestions",
            "Suggestions dans le menu Démarrer",
            "Ne plus afficher d’applications suggérées (publicités) dans le menu Démarrer.",
            cdm_off(&["SubscribedContent-338388Enabled", "SystemPaneSuggestionsEnabled"]),
        ),
        simple(
            "windows-tips",
            "Astuces et notifications « Bienvenue dans Windows »",
            "Désactiver les astuces, l’écran « Terminons la configuration » et les notifications promotionnelles.",
            cdm_off(&["SubscribedContent-338389Enabled", "SoftLandingEnabled", "SubscribedContent-310093Enabled"]),
        ),
        simple(
            "settings-suggestions",
            "Contenu suggéré dans les Paramètres",
            "Ne plus afficher de contenu suggéré dans l’application Paramètres.",
            cdm_off(&["SubscribedContent-338393Enabled", "SubscribedContent-353694Enabled", "SubscribedContent-353696Enabled"]),
        ),
        simple(
            "sponsored-apps",
            "Installation automatique d’applications sponsorisées",
            "Empêcher Windows d’installer en silence des jeux et applications promotionnels (Candy Crush, TikTok…).",
            cdm_off(&["SilentInstalledAppsEnabled", "OemPreInstalledAppsEnabled", "PreInstalledAppsEnabled"]),
        ),
        simple(
            "lockscreen-tips",
            "Anecdotes et publicités sur l’écran de verrouillage",
            "Retirer les anecdotes, astuces et publicités de l’écran de verrouillage.",
            cdm_off(&["RotatingLockScreenOverlayEnabled", "SubscribedContent-338387Enabled"]),
        ),
        Tweak {
            restart: Some("Réouvrir la session"),
            status: Status::Optional,
            risk_note: "Faible : la recherche du menu Démarrer ne montre plus de résultats Bing, uniquement tes fichiers et applications.",
            impact_note: "Faible : ce que tu tapes dans Démarrer n’est plus envoyé à Bing ; recherche plus rapide.",
            ..simple(
                "web-search",
                "Recherche Bing dans le menu Démarrer",
                "Désactiver les résultats web dans la recherche du menu Démarrer.",
                vec![(Hive::Hkcu, r"Software\Policies\Microsoft\Windows\Explorer", "DisableSearchBoxSuggestions", Some(dword(0)), dword(1))],
            )
        },
    ]
}

fn data_tweaks() -> Vec<Tweak> {
    vec![
        Tweak {
            id: "telemetry-level",
            module: M,
            category: DATA,
            title: "Niveau des données de diagnostic",
            advice: "Limiter les données de diagnostic au niveau « obligatoire » (minimum pour les éditions Famille/Pro).",
            status: Status::Recommended,
            risk: Level::Low,
            risk_note: "Faible : Windows Update et le Microsoft Store fonctionnent normalement ; Paramètres affichera « Certains paramètres sont gérés par votre organisation ».",
            impact: Level::Medium,
            impact_note: "Modéré : beaucoup moins de données d’utilisation envoyées à Microsoft.",
            restart: Some("Redémarrage"),
            values: vec![(
                Hive::Hklm,
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection",
                "AllowTelemetry",
                Some(dword(3)),
                dword(1),
            )],
        },
        Tweak {
            id: "feedback-frequency",
            module: M,
            category: DATA,
            title: "Demandes de commentaires",
            advice: "Ne plus afficher les questionnaires « Comment évalueriez-vous… » de Windows.",
            status: Status::Optional,
            risk: Level::Low,
            risk_note: "Aucun.",
            impact: Level::Low,
            impact_note: "Faible : moins d’interruptions.",
            restart: None,
            values: vec![(Hive::Hkcu, r"Software\Microsoft\Siuf\Rules", "NumberOfSIUFInPeriod", None, dword(0))],
        },
        Tweak {
            id: "online-speech",
            module: M,
            category: DATA,
            title: "Reconnaissance vocale en ligne",
            advice: "Désactiver l’envoi de ta voix aux serveurs Microsoft pour la dictée et Cortana.",
            status: Status::Optional,
            risk: Level::Low,
            risk_note: "Faible : la dictée vocale de Windows (Win+H) ne fonctionnera plus.",
            impact: Level::Low,
            impact_note: "Faible : ta voix n’est plus envoyée en ligne.",
            restart: None,
            values: vec![(
                Hive::Hkcu,
                r"Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy",
                "HasAccepted",
                Some(dword(0)),
                dword(0),
            )],
        },
        Tweak {
            id: "inking-typing",
            module: M,
            category: DATA,
            title: "Personnalisation de l’écriture manuscrite et de la saisie",
            advice: "Ne plus collecter ce que tu tapes et écris pour construire un dictionnaire personnel.",
            status: Status::Optional,
            risk: Level::Low,
            risk_note: "Faible : suggestions de saisie un peu moins personnalisées (surtout sur écran tactile).",
            impact: Level::Low,
            impact_note: "Faible : moins de données de saisie conservées et envoyées.",
            restart: None,
            values: vec![
                (Hive::Hkcu, r"Software\Microsoft\InputPersonalization", "RestrictImplicitInkCollection", Some(dword(0)), dword(1)),
                (Hive::Hkcu, r"Software\Microsoft\InputPersonalization", "RestrictImplicitTextCollection", Some(dword(0)), dword(1)),
                (
                    Hive::Hkcu,
                    r"Software\Microsoft\InputPersonalization\TrainedDataStore",
                    "HarvestContacts",
                    Some(dword(1)),
                    dword(0),
                ),
            ],
        },
    ]
}

/// Converts a Windows FILETIME (100 ns since 1601) into days elapsed until now.
fn days_since(filetime: u64) -> Option<u64> {
    let unix = (filetime / 10_000_000).checked_sub(11_644_473_600)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(now.saturating_sub(unix) / 86_400)
}

fn allowed(value: Option<Val>) -> bool {
    matches!(value, Some(Val::Str(s)) if s.eq_ignore_ascii_case("Allow"))
}

fn permission(reg: &impl RegRead, capability: &str, id: &'static str, title: &'static str, page: &str) -> Check {
    let base = format!(r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{capability}");
    let check = Check::new(M, id, APPS, title);
    let global = reg.get(Hive::Hkcu, &base, "Value");
    if global.is_none() {
        return check.finding("Réglage introuvable.");
    }
    if !allowed(global) {
        return check.finding("Accès désactivé pour toutes les applications.").status(Status::Optimal);
    }
    let store: Vec<String> = reg
        .subkeys(Hive::Hkcu, &base)
        .into_iter()
        .filter(|k| !k.eq_ignore_ascii_case("NonPackaged"))
        .filter(|k| allowed(reg.get(Hive::Hkcu, &format!(r"{base}\{k}"), "Value")))
        .map(|k| k.split('_').next().unwrap_or(&k).rsplit('.').next().unwrap_or(&k).to_string())
        .collect();
    let desktop_base = format!(r"{base}\NonPackaged");
    let mut desktop: Vec<(String, Option<u64>)> = reg
        .subkeys(Hive::Hkcu, &desktop_base)
        .into_iter()
        .map(|k| {
            let used = match reg.get(Hive::Hkcu, &format!(r"{desktop_base}\{k}"), "LastUsedTimeStop") {
                Some(Val::Qword(t)) if t > 0 => days_since(t),
                _ => None,
            };
            (k.rsplit('#').next().unwrap_or(&k).to_string(), used)
        })
        .collect();
    desktop.sort_by_key(|(_, used)| used.unwrap_or(u64::MAX));
    let mut seen = std::collections::HashSet::new();
    desktop.retain(|(name, _)| seen.insert(name.to_lowercase()));
    let mut lines = vec![format!(
        "Applications du Store autorisées ({}) : {}",
        store.len(),
        if store.is_empty() { "aucune".into() } else { store.join(", ") }
    )];
    if !desktop.is_empty() {
        lines.push(format!("Programmes de bureau l’ayant déjà utilisé ({}) :", desktop.len()));
        lines.extend(desktop.iter().take(8).map(|(name, used)| match used {
            Some(d) => format!("  • {name} — il y a {d} j"),
            None => format!("  • {name}"),
        }));
    }
    check
        .finding(lines.join("\n"))
        .status(Status::Manual)
        .advice("Passer la liste en revue et retirer l’accès aux applications qui n’en ont pas besoin.")
        .risk(Level::Low, "Faible : une application privée d’accès te le redemandera.")
        .impact(Level::Low, "Faible : limite qui peut te voir, t’entendre ou te localiser.")
        .open(page)
}

pub fn checks(reg: &impl RegRead) -> Vec<Check> {
    let mut out: Vec<Check> = ad_tweaks().into_iter().chain(data_tweaks()).map(|t| t.check(reg)).collect();
    out.extend(service_check(
        reg,
        M,
        DATA,
        &Service {
            name: "DiagTrack",
            title: "Service de télémétrie (Expériences utilisateur connectées)",
            risk: Level::Low,
            risk_note: "Faible : Windows Update fonctionne ; certains outils de diagnostic de Microsoft perdent des informations.",
            impact: Level::Low,
            impact_note: "Faible : moins de données envoyées et un service de moins en arrière-plan.",
        },
    ));
    out.push(permission(reg, "webcam", "permission-webcam", "Applications autorisées à utiliser la caméra", "ms-settings:privacy-webcam"));
    out.push(permission(
        reg,
        "microphone",
        "permission-microphone",
        "Applications autorisées à utiliser le micro",
        "ms-settings:privacy-microphone",
    ));
    out.push(permission(reg, "location", "permission-location", "Applications autorisées à utiliser la position", "ms-settings:privacy-location"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::fake::Fake;

    const CAM: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam";

    #[test]
    fn lists_apps_allowed_to_use_the_camera() {
        let reg = Fake::default()
            .with(Hive::Hkcu, CAM, "Value", Val::Str("Allow".into()))
            .with(Hive::Hkcu, &format!(r"{CAM}\Microsoft.WindowsCamera_8wekyb3d8bbwe"), "Value", Val::Str("Allow".into()))
            .with(Hive::Hkcu, &format!(r"{CAM}\Contoso.Spy_abc"), "Value", Val::Str("Deny".into()))
            .with(Hive::Hkcu, &format!(r"{CAM}\NonPackaged\C:#Apps#discord.exe"), "LastUsedTimeStop", Val::Qword(0));
        let check = permission(&reg, "webcam", "permission-webcam", "t", "p");
        assert_eq!(check.status, Status::Manual);
        assert!(check.finding.contains("(1) : windowscamera"), "{}", check.finding);
        assert!(check.finding.contains("discord.exe"));
        assert!(!check.finding.contains("spy"));

        let denied = Fake::default().with(Hive::Hkcu, CAM, "Value", Val::Str("Deny".into()));
        assert_eq!(permission(&denied, "webcam", "permission-webcam", "t", "p").status, Status::Optimal);
    }

    #[test]
    fn missing_suggestion_values_count_as_enabled() {
        let checks = checks(&Fake::default());
        let start = checks.iter().find(|c| c.id == "start-suggestions").unwrap();
        assert_eq!(start.status, Status::Recommended);
        assert!(start.applicable());
    }
}
