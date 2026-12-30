use crate::facts::Facts;
use crate::modules;
use crate::power::{self, PowerState};
use crate::registry::{show, Hive, RegRead, Val};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    Low,
    Medium,
    High,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Level::Low => "Faible",
            Level::Medium => "Modéré",
            Level::High => "Élevé",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Status {
    /// Something is wrong and needs attention (crash, disabled protection, failing disk…).
    Problem,
    Recommended,
    Optional,
    Manual,
    Info,
    Optimal,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Problem => "Problème",
            Status::Recommended => "Recommandé",
            Status::Optional => "Optionnel",
            Status::Manual => "Action manuelle",
            Status::Info => "Information",
            Status::Optimal => "OK",
        }
    }

    /// Statuses that are shown by default and counted as "to look at".
    pub fn actionable(self) -> bool {
        self < Status::Info
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Module {
    Gaming,
    Security,
    Privacy,
    Diagnostics,
    Hardware,
    Storage,
    Network,
}

impl Module {
    pub const ALL: [Module; 7] = [
        Module::Gaming,
        Module::Security,
        Module::Privacy,
        Module::Diagnostics,
        Module::Hardware,
        Module::Storage,
        Module::Network,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Module::Gaming => "Performances en jeu",
            Module::Security => "Bilan de sécurité",
            Module::Privacy => "Confidentialité",
            Module::Diagnostics => "Lenteurs et plantages",
            Module::Hardware => "Vérification matérielle",
            Module::Storage => "Nettoyage du stockage",
            Module::Network => "Diagnostic réseau",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Module::Gaming => "🎮",
            Module::Security => "🛡",
            Module::Privacy => "🔒",
            Module::Diagnostics => "🩺",
            Module::Hardware => "🔧",
            Module::Storage => "🧹",
            Module::Network => "🌐",
        }
    }

    pub fn tagline(self) -> &'static str {
        match self {
            Module::Gaming => "Réglages Windows qui influencent les FPS, la latence et la régularité.",
            Module::Security => "Antivirus, pare-feu, mises à jour, chiffrement et protections du démarrage.",
            Module::Privacy => "Publicités, télémétrie, suggestions et accès des applications à la caméra, au micro et à la position.",
            Module::Diagnostics => "Écrans bleus, arrêts brutaux, erreurs matérielles, applications qui plantent et ce qui ralentit le PC.",
            Module::Hardware => "Contrôles après montage : mémoire, écran, carte graphique, pilotes et BIOS.",
            Module::Storage => "Espace disque, fichiers temporaires et caches que l’on peut vider sans risque.",
            Module::Network => "Type de connexion, latence, pertes de paquets et vitesse des serveurs DNS.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegChange {
    pub hive: Hive,
    pub path: String,
    pub name: String,
    pub before: Option<Val>,
    pub after: Option<Val>,
}

/// IPv4 DNS servers of one network adapter; an empty list means "automatic (DHCP)".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsChange {
    pub adapter_guid: String,
    pub adapter: String,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cleanup {
    pub dirs: Vec<PathBuf>,
    pub min_age_hours: u64,
    pub recycle_bin: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Registry(Vec<RegChange>),
    Power(power::Change),
    Dns(DnsChange),
    /// Irreversible: deletes cache or temporary files.
    Clean(Cleanup),
    /// Opens a Windows settings page, a tool or a web page; nothing is changed by the app.
    Open(String),
}

#[derive(Clone, Debug)]
pub struct Check {
    pub id: String,
    pub module: Module,
    pub category: &'static str,
    pub title: String,
    pub finding: String,
    pub advice: String,
    pub status: Status,
    pub risk: Level,
    pub risk_note: String,
    pub impact: Level,
    pub impact_note: String,
    pub action: Option<Action>,
    pub admin: bool,
    pub restart: Option<&'static str>,
}

impl Check {
    /// An information-only check; refine it with the builder methods below.
    pub fn new(module: Module, id: impl Into<String>, category: &'static str, title: impl Into<String>) -> Self {
        Check {
            id: id.into(),
            module,
            category,
            title: title.into(),
            finding: String::new(),
            advice: String::new(),
            status: Status::Info,
            risk: Level::Low,
            risk_note: "Aucun : simple constat.".into(),
            impact: Level::Low,
            impact_note: "—".into(),
            action: None,
            admin: false,
            restart: None,
        }
    }

    pub fn finding(mut self, text: impl Into<String>) -> Self {
        self.finding = text.into();
        self
    }

    pub fn advice(mut self, text: impl Into<String>) -> Self {
        self.advice = text.into();
        self
    }

    pub fn status(mut self, status: Status) -> Self {
        self.status = status;
        self
    }

    pub fn risk(mut self, level: Level, note: impl Into<String>) -> Self {
        self.risk = level;
        self.risk_note = note.into();
        self
    }

    pub fn impact(mut self, level: Level, note: impl Into<String>) -> Self {
        self.impact = level;
        self.impact_note = note.into();
        self
    }

    pub fn action(mut self, action: Action) -> Self {
        self.action = Some(action);
        self
    }

    pub fn open(self, target: impl Into<String>) -> Self {
        self.action(Action::Open(target.into()))
    }

    pub fn admin(mut self, admin: bool) -> Self {
        self.admin = admin;
        self
    }

    pub fn restart(mut self, when: &'static str) -> Self {
        self.restart = Some(when);
        self
    }

    pub fn applicable(&self) -> bool {
        matches!(
            self.action,
            Some(Action::Registry(_) | Action::Power(_) | Action::Dns(_) | Action::Clean(_))
        )
    }

    pub fn reversible(&self) -> bool {
        matches!(self.action, Some(Action::Registry(_) | Action::Power(_) | Action::Dns(_)))
    }
}

/// Declarative registry tweak: each value is compared with its desired state.
pub struct Tweak {
    pub id: &'static str,
    pub module: Module,
    pub category: &'static str,
    pub title: &'static str,
    pub advice: &'static str,
    pub status: Status,
    pub risk: Level,
    pub risk_note: &'static str,
    pub impact: Level,
    pub impact_note: &'static str,
    pub restart: Option<&'static str>,
    /// (hive, path, name, value Windows uses when absent, desired value)
    pub values: Vec<(Hive, &'static str, &'static str, Option<Val>, Val)>,
}

impl Tweak {
    pub fn check(self, reg: &impl RegRead) -> Check {
        let mut changes = Vec::new();
        let mut finding = Vec::new();
        for (hive, path, name, default, desired) in &self.values {
            let current = reg.get(*hive, path, name);
            let effective = current.clone().or_else(|| default.clone());
            if effective.as_ref() == Some(desired) {
                finding.push(format!("{name} = {} (OK)", show(&current)));
            } else {
                finding.push(format!("{name} = {} → {desired}", show(&current)));
                changes.push(RegChange {
                    hive: *hive,
                    path: (*path).into(),
                    name: (*name).into(),
                    before: current,
                    after: Some(desired.clone()),
                });
            }
        }
        let mut check = Check::new(self.module, self.id, self.category, self.title)
            .finding(finding.join("\n"))
            .advice(self.advice)
            .status(if changes.is_empty() { Status::Optimal } else { self.status })
            .risk(self.risk, self.risk_note)
            .impact(self.impact, self.impact_note);
        check.restart = self.restart;
        if !changes.is_empty() {
            check.action = Some(Action::Registry(changes));
        }
        check
    }
}

pub fn dword(v: u32) -> Val {
    Val::Dword(v)
}

pub fn text(v: &str) -> Val {
    Val::Str(v.into())
}

/// Builds every recommendation from data that was only read.
pub fn evaluate(reg: &impl RegRead, facts: &Facts, power: &Result<PowerState, String>) -> Vec<Check> {
    let mut checks = modules::gaming::checks(reg, facts, power);
    checks.extend(modules::security::checks(reg, facts));
    checks.extend(modules::privacy::checks(reg));
    checks.extend(modules::diagnostics::checks(reg, facts));
    checks.extend(modules::hardware::checks(reg, facts));
    checks.extend(modules::storage::checks(reg, facts));
    checks.extend(modules::network::checks(reg, facts));
    for check in &mut checks {
        match &check.action {
            Some(Action::Registry(changes)) => {
                check.admin = changes.iter().any(|c| c.hive == Hive::Hklm);
            }
            Some(Action::Dns(_)) => check.admin = true,
            _ => {}
        }
    }
    checks.sort_by(|a, b| {
        (a.module, a.status, a.category, b.impact, a.risk).cmp(&(b.module, b.status, b.category, a.impact, b.risk))
    });
    checks
}

/// Module health from 0 to 100, based on the checks that can be acted upon.
pub fn score(checks: &[Check], module: Module) -> Option<u32> {
    let weights: Vec<f32> = checks
        .iter()
        .filter(|c| c.module == module && c.status != Status::Info)
        .map(|c| match c.status {
            Status::Optimal => 1.0,
            Status::Optional | Status::Manual if c.impact == Level::Low => 0.85,
            Status::Optional => 0.7,
            Status::Manual => 0.6,
            Status::Recommended => 0.35,
            Status::Problem => 0.0,
            Status::Info => 1.0,
        })
        .collect();
    (!weights.is_empty()).then(|| (100.0 * weights.iter().sum::<f32>() / weights.len() as f32).round() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::fake::Fake;

    #[test]
    fn evaluation_never_writes_and_ids_are_unique() {
        let reg = Fake::default();
        let checks = evaluate(&reg, &Facts::default(), &Err("x".into()));
        assert_eq!(*reg.writes.borrow(), 0);
        let mut ids: Vec<&str> = checks.iter().map(|c| c.id.as_str()).collect();
        ids.sort();
        let before = ids.len();
        ids.dedup();
        assert_eq!(before, ids.len(), "duplicate check ids");
        for module in Module::ALL {
            assert!(checks.iter().any(|c| c.module == module), "{module:?} empty");
        }
    }

    #[test]
    fn score_rewards_optimal_and_penalises_problems() {
        let make = |status| Check::new(Module::Security, "x", "c", "t").status(status);
        assert_eq!(score(&[make(Status::Optimal), make(Status::Info)], Module::Security), Some(100));
        assert_eq!(score(&[make(Status::Optimal), make(Status::Problem)], Module::Security), Some(50));
        assert_eq!(score(&[make(Status::Info)], Module::Security), None);
    }

    #[test]
    #[ignore = "interroge le PC Windows réel, en lecture seule (≈ 20 s)"]
    fn evaluates_live_pc_read_only() {
        let facts = crate::facts::scan().unwrap();
        let checks = evaluate(&crate::registry::Live, &facts, &power::scan());
        for module in Module::ALL {
            println!("\n===== {} (score {:?})", module.label(), score(&checks, module));
            for c in checks.iter().filter(|c| c.module == module) {
                println!(
                    "[{}] {} | {} | risque {} | impact {} | applicable {}\n    {}",
                    c.status.label(),
                    c.category,
                    c.title,
                    c.risk.label(),
                    c.impact.label(),
                    c.applicable(),
                    c.finding.replace('\n', "\n    ")
                );
            }
        }
        println!("erreurs : {:?}", facts.all_errors());
        assert!(checks.len() > 30);
    }
}
