use super::{service_check, Service};
use crate::checks::{dword, text, Action, Check, Level, Module, RegChange, Status, Tweak};
use crate::facts::Facts;
use crate::power::{self, PowerState, PERFORMANCE, SAVER};
use crate::registry::{show, Hive, RegRead, Val};

const M: Module = Module::Gaming;
const GAMES: &str = "Jeux et Game Bar";
const GRAPHICS: &str = "Graphismes";
const POWER: &str = "Alimentation et processeur";
const SYSTEM: &str = "Système et arrière-plan";
const SECURITY: &str = "Sécurité et virtualisation";
const INPUT: &str = "Souris";

const MMCSS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile";
const MMCSS_GAMES: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games";
const DX_PREFS: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
const DX_GLOBAL: &str = "DirectXUserGlobalSettings";
pub const HVCI: &str =
    r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity";

fn tweaks(facts: &Facts) -> Vec<Tweak> {
    vec![
        Tweak {
            id: "game-mode",
            module: M,
            category: GAMES,
            title: "Mode Jeu de Windows",
            advice: "Activer le Mode Jeu : Windows donne la priorité au jeu au premier plan et limite les mises à jour pendant la partie.",
            status: Status::Recommended,
            risk: Level::Low,
            risk_note: "Faible : réglage officiel de Windows, réversible à tout moment.",
            impact: Level::Low,
            impact_note: "Faible à modéré : surtout une meilleure régularité des images sur les PC chargés en arrière-plan.",
            restart: None,
            values: vec![(Hive::Hkcu, r"Software\Microsoft\GameBar", "AutoGameModeEnabled", Some(dword(1)), dword(1))],
        },
        Tweak {
            id: "background-recording",
            module: M,
            category: GAMES,
            title: "Enregistrement en arrière-plan (« Enregistrer ce qui s’est passé »)",
            advice: "Désactiver l’enregistrement continu de la Game Bar ; les captures manuelles restent possibles.",
            status: Status::Recommended,
            risk: Level::Low,
            risk_note: "Faible : tu perds la capture rétroactive des dernières secondes de jeu.",
            impact: Level::Medium,
            impact_note: "Modéré : l’encodage vidéo permanent consomme du GPU et du disque pendant le jeu.",
            restart: None,
            values: vec![(Hive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\GameDVR", "HistoricalCaptureEnabled", Some(dword(0)), dword(0))],
        },
        Tweak {
            id: "transparency",
            module: M,
            category: GRAPHICS,
            title: "Effets de transparence de l’interface",
            advice: "Désactiver la transparence des fenêtres, de la barre des tâches et du menu Démarrer.",
            status: Status::Optional,
            risk: Level::Low,
            risk_note: "Faible : changement purement esthétique.",
            impact: Level::Low,
            impact_note: "Faible : gain surtout perceptible sur GPU intégré ou en jeu fenêtré.",
            restart: None,
            values: vec![(Hive::Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency", Some(dword(1)), dword(0))],
        },
        Tweak {
            id: "mouse-acceleration",
            module: M,
            category: INPUT,
            title: "Accélération de la souris (« Améliorer la précision du pointeur »)",
            advice: "Désactiver l’accélération pour un déplacement constant, indépendant de la vitesse du geste.",
            status: Status::Optional,
            risk: Level::Low,
            risk_note: "Faible : la sensation du pointeur change sur le bureau ; il faudra peut-être réajuster la sensibilité.",
            impact: Level::Medium,
            impact_note: "Aucun gain de FPS ; meilleure constance de visée dans les jeux qui n’utilisent pas l’entrée brute.",
            restart: Some("Déconnexion de la session"),
            values: vec![
                (Hive::Hkcu, r"Control Panel\Mouse", "MouseSpeed", Some(text("1")), text("0")),
                (Hive::Hkcu, r"Control Panel\Mouse", "MouseThreshold1", Some(text("6")), text("0")),
                (Hive::Hkcu, r"Control Panel\Mouse", "MouseThreshold2", Some(text("10")), text("0")),
            ],
        },
        Tweak {
            id: "power-throttling",
            module: M,
            category: POWER,
            title: "Limitation de puissance des processus (Power Throttling)",
            advice: "Désactiver la limitation de puissance que Windows applique aux processus jugés en arrière-plan (lanceurs, overlays, outils de streaming).",
            status: Status::Optional,
            risk: if facts.laptop { Level::Medium } else { Level::Low },
            risk_note: if facts.laptop {
                "Modéré sur portable : autonomie réduite et chauffe accrue sur batterie."
            } else {
                "Faible sur PC fixe : consommation légèrement plus élevée au repos."
            },
            impact: Level::Low,
            impact_note: "Faible : le jeu au premier plan n’est normalement pas bridé ; utile surtout pour les outils annexes.",
            restart: Some("Redémarrage"),
            values: vec![(Hive::Hklm, r"SYSTEM\CurrentControlSet\Control\Power\PowerThrottling", "PowerThrottlingOff", Some(dword(0)), dword(1))],
        },
        Tweak {
            id: "mmcss-profile",
            module: M,
            category: SYSTEM,
            title: "Profil multimédia du système (MMCSS)",
            advice: "Réserver moins de temps CPU aux tâches de fond (SystemResponsiveness : 10 au lieu de 20) et lever la limitation réseau multimédia.",
            status: Status::Optional,
            risk: Level::Low,
            risk_note: "Faible : les tâches de fond peuvent être un peu moins réactives pendant le jeu.",
            impact: Level::Low,
            impact_note: "Faible et variable selon les jeux ; à valider par une mesure avant/après.",
            restart: Some("Redémarrage"),
            values: vec![
                (Hive::Hklm, MMCSS, "SystemResponsiveness", Some(dword(20)), dword(10)),
                (Hive::Hklm, MMCSS, "NetworkThrottlingIndex", Some(dword(10)), dword(0xFFFF_FFFF)),
            ],
        },
        Tweak {
            id: "mmcss-games",
            module: M,
            category: SYSTEM,
            title: "Priorité de la tâche multimédia « Games »",
            advice: "Donner une priorité CPU et d’E/S élevée aux jeux qui s’enregistrent auprès du planificateur multimédia.",
            status: Status::Optional,
            risk: Level::Low,
            risk_note: "Faible : ne concerne que les jeux qui utilisent MMCSS.",
            impact: Level::Low,
            impact_note: "Faible : effet limité aux titres compatibles.",
            restart: Some("Redémarrage"),
            values: vec![
                (Hive::Hklm, MMCSS_GAMES, "GPU Priority", Some(dword(8)), dword(8)),
                (Hive::Hklm, MMCSS_GAMES, "Priority", Some(dword(2)), dword(6)),
                (Hive::Hklm, MMCSS_GAMES, "Scheduling Category", Some(text("Medium")), text("High")),
                (Hive::Hklm, MMCSS_GAMES, "SFIO Priority", Some(text("Normal")), text("High")),
            ],
        },
    ]
}

const SERVICES: [Service; 2] = [
    Service {
        name: "SysMain",
        title: "Service SysMain (préchargement / Superfetch)",
        risk: Level::Medium,
        risk_note: "Modéré : démarrage des applications parfois plus lent, surtout sur disque dur.",
        impact: Level::Low,
        impact_note: "Faible sur SSD : réduit l’activité disque et mémoire en arrière-plan.",
    },
    Service {
        name: "WSearch",
        title: "Service Windows Search (indexation)",
        risk: Level::Medium,
        risk_note: "Modéré : la recherche du menu Démarrer et d’Outlook devient lente ou incomplète.",
        impact: Level::Low,
        impact_note: "Faible : supprime les pics d’indexation disque/CPU pendant le jeu.",
    },
];

pub fn dx_get<'a>(settings: &'a str, key: &str) -> Option<&'a str> {
    settings
        .split(';')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v)
}

pub fn dx_set(settings: &str, key: &str, value: &str) -> String {
    let mut out = String::new();
    let mut found = false;
    for pair in settings.split(';').filter(|p| !p.is_empty()) {
        match pair.split_once('=') {
            Some((k, _)) if k == key => {
                found = true;
                out.push_str(&format!("{key}={value};"));
            }
            _ => {
                out.push_str(pair);
                out.push(';');
            }
        }
    }
    if !found {
        out.push_str(&format!("{key}={value};"));
    }
    out
}

fn graphics(reg: &impl RegRead, facts: &Facts) -> Vec<Check> {
    let mut out = Vec::new();
    let title = "Planification GPU à accélération matérielle (HAGS)";
    out.push(match reg.get(Hive::Hklm, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode") {
        None => Check::new(M, "hags", GRAPHICS, title)
            .finding("Réglage non exposé : GPU ou pilote non compatible, ou valeur par défaut du pilote."),
        Some(_) => Tweak {
            id: "hags",
            module: M,
            category: GRAPHICS,
            title,
            advice: "Activer HAGS : le GPU gère lui-même sa file de travail (requis pour la génération d’images DLSS 3 / FSR 3 sur certains pilotes).",
            status: Status::Optional,
            risk: Level::Medium,
            risk_note: "Modéré : quelques jeux ou logiciels de capture réagissent mal selon le pilote ; redémarrage nécessaire.",
            impact: Level::Low,
            impact_note: "Faible à modéré : latence légèrement réduite, gains très variables selon GPU et pilote.",
            restart: Some("Redémarrage"),
            values: vec![(Hive::Hklm, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode", None, dword(2))],
        }
        .check(reg),
    });

    if facts.build() >= 22000 {
        let current = reg.get(Hive::Hkcu, DX_PREFS, DX_GLOBAL);
        let settings = match &current {
            Some(Val::Str(s)) => s.clone(),
            _ => String::new(),
        };
        let state = dx_get(&settings, "SwapEffectUpgradeEnable");
        let mut check = Check::new(M, "windowed-optimizations", GRAPHICS, "Optimisations pour les jeux fenêtrés")
            .finding(format!(
                "SwapEffectUpgradeEnable : {}",
                state.unwrap_or("absent (défaut Windows selon la version)")
            ))
            .advice("Activer le modèle de présentation moderne pour les jeux DirectX 10/11 en fenêtré ou plein écran fenêtré.")
            .status(match state {
                Some("1") => Status::Optimal,
                Some(_) => Status::Recommended,
                None => Status::Optional,
            })
            .risk(Level::Low, "Faible : réglage officiel de Windows 11 ; certains vieux jeux peuvent mal le supporter.")
            .impact(Level::Medium, "Modéré en fenêtré : latence réduite et prise en charge de l’Auto HDR / VRR.")
            .restart("Relancer les jeux");
        if state != Some("1") {
            check = check.action(Action::Registry(vec![RegChange {
                hive: Hive::Hkcu,
                path: DX_PREFS.into(),
                name: DX_GLOBAL.into(),
                before: current.clone(),
                after: Some(Val::Str(dx_set(&settings, "SwapEffectUpgradeEnable", "1"))),
            }]));
        }
        out.push(check);
    }
    out
}

fn power_check(power: &Result<PowerState, String>) -> Check {
    let title = "Mode d’alimentation";
    let state = match power {
        Ok(state) => state,
        Err(err) => return Check::new(M, "power-plan", POWER, title).finding(format!("Lecture impossible : {err}")),
    };
    let finding = format!("Mode actif : {}", power::label(state.active));
    if let Some(option) = state.choices().into_iter().next() {
        return Check::new(M, "power-plan", POWER, format!("{title} : passer à « {} »", power::label(option.change.target)))
            .finding(finding)
            .advice(format!("Passer au mode « {} ».", power::label(option.change.target)))
            .status(if state.active == SAVER { Status::Recommended } else { Status::Optional })
            .risk(if option.change.target == PERFORMANCE { Level::Medium } else { Level::Low }, option.risk)
            .impact(if state.active == SAVER { Level::High } else { Level::Low }, option.impact)
            .action(Action::Power(option.change));
    }
    let check = Check::new(M, "power-plan", POWER, title).finding(finding);
    if state.active == PERFORMANCE {
        check.status(Status::Optimal)
    } else {
        check.advice("Mode personnalisé ou du constructeur : vérifie qu’il ne bride pas le processeur.")
    }
}

fn memory_integrity(reg: &impl RegRead, facts: &Facts) -> Vec<Check> {
    let current = reg.get(Hive::Hklm, HVCI, "Enabled");
    let configured = current == Some(dword(1));
    let running = facts.hvci_running == Some(true);
    let mut check = Check::new(M, "memory-integrity", SECURITY, "Intégrité de la mémoire (HVCI / isolation du noyau)")
        .finding(format!(
            "Configuration : {} ; en cours d’exécution : {}",
            show(&current),
            super::yes_no(facts.hvci_running)
        ))
        .advice("Désactiver l’intégrité de la mémoire ; Microsoft indique qu’elle peut réduire les performances de certains jeux.")
        .status(Status::Optimal)
        .risk(Level::High, "Élevé : réduit la protection du noyau contre les pilotes malveillants. Certains anti-triche peuvent l’exiger. Peut être imposé par une stratégie d’entreprise.")
        .impact(Level::Medium, "Modéré : de 0 à ~10 % selon le jeu et le processeur.")
        .admin(true)
        .restart("Redémarrage");
    if configured {
        check = check.status(Status::Optional).action(Action::Registry(vec![RegChange {
            hive: Hive::Hklm,
            path: HVCI.into(),
            name: "Enabled".into(),
            before: current,
            after: Some(dword(0)),
        }]));
    } else if running {
        check = check
            .status(Status::Manual)
            .advice("Actif sans valeur locale modifiable (stratégie ou UEFI) : à gérer depuis Sécurité Windows > Sécurité de l’appareil.")
            .open("windowsdefender://coreisolation");
    }
    let mut out = vec![check];
    if facts.vbs_running == Some(true) && !running {
        out.push(
            Check::new(M, "vbs", SECURITY, "Sécurité basée sur la virtualisation (VBS)")
                .finding("VBS est active (Hyper-V, WSL, Credential Guard ou autre fonctionnalité). Impact faible en jeu sans HVCI."),
        );
    }
    out
}

pub fn checks(reg: &impl RegRead, facts: &Facts, power: &Result<PowerState, String>) -> Vec<Check> {
    let mut out: Vec<Check> = tweaks(facts).into_iter().map(|t| t.check(reg)).collect();
    out.push(power_check(power));
    out.extend(graphics(reg, facts));
    out.extend(SERVICES.iter().filter_map(|s| service_check(reg, M, SYSTEM, s)));
    out.extend(memory_integrity(reg, facts));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::evaluate;
    use crate::registry::fake::Fake;

    fn find<'a>(checks: &'a [Check], id: &str) -> &'a Check {
        checks.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("{id} absent"))
    }

    #[test]
    fn classifies_registry_state_without_writing() {
        let reg = Fake::default()
            .with(Hive::Hkcu, r"Software\Microsoft\GameBar", "AutoGameModeEnabled", dword(0))
            .with(Hive::Hklm, HVCI, "Enabled", dword(1))
            .with(Hive::Hklm, r"SYSTEM\CurrentControlSet\Services\SysMain", "Start", dword(4));
        let checks = evaluate(&reg, &Facts::default(), &Err("x".into()));
        assert_eq!(*reg.writes.borrow(), 0);

        let game = find(&checks, "game-mode");
        assert_eq!((game.status, game.module), (Status::Recommended, Module::Gaming));
        assert!(game.applicable() && game.reversible() && !game.admin);
        // Absent value = Windows default, already optimal.
        assert_eq!(find(&checks, "background-recording").status, Status::Optimal);
        let hvci = find(&checks, "memory-integrity");
        assert_eq!((hvci.status, hvci.risk, hvci.admin), (Status::Optional, Level::High, true));
        assert_eq!(find(&checks, "service-SysMain").status, Status::Optimal);
        assert!(checks.iter().all(|c| c.id != "service-WSearch"), "absent service skipped");
    }

    #[test]
    fn edits_one_directx_key_and_keeps_others() {
        let s = "VRROptimizeEnable=1;SwapEffectUpgradeEnable=0;";
        assert_eq!(dx_get(s, "SwapEffectUpgradeEnable"), Some("0"));
        assert_eq!(dx_set(s, "SwapEffectUpgradeEnable", "1"), "VRROptimizeEnable=1;SwapEffectUpgradeEnable=1;");
        assert_eq!(dx_set("", "SwapEffectUpgradeEnable", "1"), "SwapEffectUpgradeEnable=1;");
    }
}
