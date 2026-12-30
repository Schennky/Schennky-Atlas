pub mod diagnostics;
pub mod gaming;
pub mod hardware;
pub mod network;
pub mod privacy;
pub mod security;
pub mod storage;

use crate::checks::{Action, Check, Level, Module, RegChange, Status};
use crate::registry::{Hive, RegRead, Val};

/// Windows service "Start" value: 2 automatic, 3 manual, 4 disabled.
pub fn service_start(value: &Val) -> &'static str {
    match value {
        Val::Dword(2) => "automatique",
        Val::Dword(3) => "manuel",
        Val::Dword(4) => "désactivé",
        _ => "autre",
    }
}

pub struct Service {
    pub name: &'static str,
    pub title: &'static str,
    pub risk: Level,
    pub risk_note: &'static str,
    pub impact: Level,
    pub impact_note: &'static str,
}

/// Proposes disabling a service that exists on this PC.
pub fn service_check(reg: &impl RegRead, module: Module, category: &'static str, svc: &Service) -> Option<Check> {
    let path = format!(r"SYSTEM\CurrentControlSet\Services\{}", svc.name);
    let current = reg.get(Hive::Hklm, &path, "Start")?;
    let disabled = current == Val::Dword(4);
    let mut check = Check::new(module, format!("service-{}", svc.name), category, svc.title)
        .finding(format!("Type de démarrage : {}", service_start(&current)))
        .advice("Désactiver le service (il reste réactivable depuis le journal ou services.msc).")
        .status(if disabled { Status::Optimal } else { Status::Optional })
        .risk(svc.risk, svc.risk_note)
        .impact(svc.impact, svc.impact_note)
        .admin(true)
        .restart("Redémarrage");
    if !disabled {
        check = check.action(Action::Registry(vec![RegChange {
            hive: Hive::Hklm,
            path,
            name: "Start".into(),
            before: Some(current),
            after: Some(Val::Dword(4)),
        }]));
    }
    Some(check)
}

pub fn yes_no(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "oui",
        Some(false) => "non",
        None => "inconnu",
    }
}
