use crate::checks::{Action, Check, Cleanup, DnsChange, RegChange};
use crate::cleanup;
use crate::facts::gib;
use crate::power;
use crate::registry::{show, Hive, RegRead, RegWrite, Val};
use std::net::Ipv4Addr;
use crate::windows::{run, system_program};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Undo {
    Registry(Vec<RegChange>),
    Power(power::Change),
    Dns(DnsChange),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub applied_at: String,
    pub restart: Option<String>,
    pub undo: Undo,
}

fn label(c: &RegChange) -> String {
    format!("{}\\{}\\{}", c.hive.name(), c.path, c.name)
}

/// Returns the error, if any, and whether something may have been written (=> keep an undo entry).
pub fn apply_registry(reg: &impl RegWrite, changes: &[RegChange]) -> (Result<(), String>, bool) {
    for c in changes {
        let current = reg.get(c.hive, &c.path, &c.name);
        if current != c.before {
            return (
                Err(format!(
                    "{} vaut {} au lieu de {} : modifié depuis le scan, rien n’a été écrit. Relance le scan.",
                    label(c),
                    show(&current),
                    show(&c.before)
                )),
                false,
            );
        }
    }
    let mut written: Vec<&RegChange> = Vec::new();
    for c in changes {
        if let Err(err) = reg.set(c.hive, &c.path, &c.name, c.after.as_ref()) {
            let failed: Vec<String> = written
                .iter()
                .rev()
                .filter_map(|d| reg.set(d.hive, &d.path, &d.name, d.before.as_ref()).err())
                .collect();
            return if failed.is_empty() {
                (Err(format!("{err} Aucun changement conservé.")), false)
            } else {
                (
                    Err(format!("{err} Retour arrière incomplet ({}) : l’entrée reste dans le journal.", failed.join(" ; "))),
                    true,
                )
            };
        }
        written.push(c);
    }
    for c in changes {
        if reg.get(c.hive, &c.path, &c.name) != c.after {
            return (
                Err(format!("Windows ne confirme pas {} ; l’entrée reste dans le journal.", label(c))),
                true,
            );
        }
    }
    (Ok(()), true)
}

pub fn undo_registry(reg: &impl RegWrite, changes: &[RegChange]) -> Result<(), String> {
    for c in changes {
        let current = reg.get(c.hive, &c.path, &c.name);
        if current != c.after && current != c.before {
            return Err(format!(
                "{} a été modifié ailleurs (valeur {}) ; il ne sera pas écrasé.",
                label(c),
                show(&current)
            ));
        }
    }
    let mut errors = Vec::new();
    for c in changes.iter().rev() {
        if reg.get(c.hive, &c.path, &c.name) != c.before {
            if let Err(err) = reg.set(c.hive, &c.path, &c.name, c.before.as_ref()) {
                errors.push(err);
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors.join(" ; "));
    }
    match changes
        .iter()
        .find(|c| reg.get(c.hive, &c.path, &c.name) != c.before)
    {
        Some(c) => Err(format!("Windows ne confirme pas le retour de {}.", label(c))),
        None => Ok(()),
    }
}

fn valid_guid(guid: &str) -> bool {
    !guid.is_empty() && guid.chars().all(|c| c.is_ascii_hexdigit() || matches!(c, '{' | '}' | '-'))
}

fn interface_path(guid: &str) -> String {
    format!(r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{guid}")
}

/// Manually configured IPv4 DNS servers of an adapter (empty = automatic/DHCP).
pub fn static_dns(reg: &impl RegRead, guid: &str) -> Vec<String> {
    match reg.get(Hive::Hklm, &interface_path(guid), "NameServer") {
        Some(Val::Str(s)) => s.split([',', ' ']).filter(|x| !x.is_empty()).map(String::from).collect(),
        _ => Vec::new(),
    }
}

/// Builds the PowerShell script that sets (or resets to DHCP) the DNS servers; inputs are validated first.
pub fn dns_script(guid: &str, servers: &[String]) -> Result<String, String> {
    if !valid_guid(guid) {
        return Err(format!("Identifiant de carte réseau invalide : {guid}"));
    }
    if let Some(bad) = servers.iter().find(|s| s.parse::<Ipv4Addr>().is_err()) {
        return Err(format!("Adresse DNS invalide : {bad}"));
    }
    let target = if servers.is_empty() {
        "-ResetServerAddresses".to_string()
    } else {
        format!(
            "-ServerAddresses @({})",
            servers.iter().map(|s| format!("'{s}'")).collect::<Vec<_>>().join(",")
        )
    };
    Ok(format!(
        "$ErrorActionPreference='Stop'; try {{ $a = Get-NetAdapter | Where-Object {{ $_.InterfaceGuid -eq '{guid}' }} | Select-Object -First 1; \
         if (-not $a) {{ throw 'Carte réseau introuvable' }}; Set-DnsClientServerAddress -InterfaceIndex $a.ifIndex {target} }} \
         catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }}"
    ))
}

fn set_dns(reg: &impl RegRead, change: &DnsChange, from: &[String], to: &[String]) -> Result<(), String> {
    let script = dns_script(&change.adapter_guid, to)?;
    let current = static_dns(reg, &change.adapter_guid);
    if current == to {
        return Ok(());
    }
    if current != from {
        return Err(format!(
            "Les DNS de {} ont changé depuis ({}) : rien n’a été modifié.",
            change.adapter,
            if current.is_empty() { "automatique".into() } else { current.join(", ") }
        ));
    }
    powershell(&script)?;
    if static_dns(reg, &change.adapter_guid) != to {
        return Err(format!("Windows ne confirme pas le changement de DNS sur {}.", change.adapter));
    }
    Ok(())
}

fn clean(cleanup: &Cleanup) -> Result<String, String> {
    let mut freed = 0;
    let mut skipped = 0;
    let mut denied = false;
    for dir in &cleanup.dirs {
        let tally = cleanup::empty_dir(dir, cleanup.min_age_hours);
        freed += tally.bytes;
        skipped += tally.skipped;
        denied |= tally.denied;
    }
    let mut parts = Vec::new();
    if !cleanup.dirs.is_empty() {
        parts.push(format!("{} libérés", gib(freed)));
    }
    if cleanup.recycle_bin {
        powershell("Clear-RecycleBin -Force -ErrorAction SilentlyContinue")?;
        parts.push("corbeille vidée".into());
    }
    if skipped > 0 {
        parts.push(format!("{skipped} fichier(s) en cours d’utilisation ignoré(s)"));
    }
    if denied {
        parts.push("certains dossiers nécessitent les droits administrateur".into());
    }
    Ok(parts.join(", "))
}

/// Applies one recommendation. Returns a short success message, and the journal entry when something
/// reversible may have changed.
pub fn apply(reg: &impl RegWrite, check: &Check) -> (Result<String, String>, Option<Entry>) {
    let entry = |undo| Entry {
        id: check.id.clone(),
        title: check.title.clone(),
        applied_at: now(),
        restart: check.restart.map(Into::into),
        undo,
    };
    match &check.action {
        Some(Action::Registry(changes)) => {
            let (result, touched) = apply_registry(reg, changes);
            (result.map(|()| done()), touched.then(|| entry(Undo::Registry(changes.clone()))))
        }
        Some(Action::Power(change)) => {
            let (result, undo) = power::apply(*change);
            (result.map(|()| done()), undo.map(|c| entry(Undo::Power(c))))
        }
        Some(Action::Dns(change)) => {
            let initial = static_dns(reg, &change.adapter_guid);
            let result = set_dns(reg, change, &change.before, &change.after);
            let touched = result.is_ok() || static_dns(reg, &change.adapter_guid) != initial;
            (result.map(|()| done()), touched.then(|| entry(Undo::Dns(change.clone()))))
        }
        Some(Action::Clean(cleanup)) => (clean(cleanup), None),
        _ => (Err("Ce point ne s’applique pas automatiquement.".into()), None),
    }
}

fn done() -> String {
    "Appliqué".into()
}

pub fn undo(reg: &impl RegWrite, entry: &Entry) -> Result<(), String> {
    match &entry.undo {
        Undo::Registry(changes) => undo_registry(reg, changes),
        Undo::Power(change) => power::restore(*change),
        Undo::Dns(change) => set_dns(reg, change, &change.after, &change.before),
    }
}

fn journal_path() -> Result<PathBuf, String> {
    let base = PathBuf::from(std::env::var("LOCALAPPDATA").map_err(|err| format!("LOCALAPPDATA : {err}"))?);
    let dir = base.join("SchennkyAtlas");
    // Keep the undo history written under the app's former name.
    let legacy = base.join("SchennkyAuditor");
    if !dir.exists() && legacy.join("journal.json").exists() {
        std::fs::rename(&legacy, &dir).map_err(|err| format!("{} : {err}", legacy.display()))?;
    }
    Ok(dir.join("journal.json"))
}

pub fn load_journal() -> Result<Vec<Entry>, String> {
    let path = journal_path()?;
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|err| format!("Journal illisible ({}) : {err}", path.display())),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(err) => Err(format!("{} : {err}", path.display())),
    }
}

pub fn save_journal(entries: &[Entry]) -> Result<(), String> {
    let path = journal_path()?;
    let dir = path.parent().ok_or("Chemin du journal invalide")?;
    std::fs::create_dir_all(dir).map_err(|err| format!("{} : {err}", dir.display()))?;
    let tmp = path.with_extension("tmp");
    let json = serde_json::to_vec_pretty(entries).map_err(|err| err.to_string())?;
    std::fs::write(&tmp, json).map_err(|err| format!("{} : {err}", tmp.display()))?;
    std::fs::rename(&tmp, &path).map_err(|err| format!("{} : {err}", path.display()))
}

fn now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil-from-days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        rem / 3600,
        rem % 3600 / 60
    )
}

/// Splits "perfmon.exe /rel" into a program and its arguments; ".msc" consoles go through mmc.exe,
/// everything else (settings URIs, folders, web pages) through the shell.
pub fn open_command(target: &str) -> (String, Vec<String>) {
    let lower = target.to_lowercase();
    let local_tool = !lower.contains(':') && !lower.contains('\\');
    if local_tool {
        if let Some(end) = lower.find(".exe") {
            let (program, args) = target.split_at(end + 4);
            return (program.to_string(), args.split_whitespace().map(String::from).collect());
        }
        if lower.ends_with(".msc") {
            return ("mmc.exe".into(), vec![target.to_string()]);
        }
    }
    ("explorer.exe".into(), vec![target.to_string()])
}

pub fn open(target: &str) -> Result<(), String> {
    let (program, args) = open_command(target);
    std::process::Command::new(&program)
        .args(&args)
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Impossible d’ouvrir {target} : {err}"))
}

fn powershell(script: &str) -> Result<Vec<u8>, String> {
    run(
        &system_program(r"WindowsPowerShell\v1.0\powershell.exe")?,
        &["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script],
    )
}

pub fn relaunch_as_admin() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|err| err.to_string())?;
    let exe = exe.to_string_lossy().replace('\'', "''");
    powershell(&format!("Start-Process -FilePath '{exe}' -Verb RunAs")).map(|_| ())
}

pub fn create_restore_point() -> Result<(), String> {
    powershell(
        "$ErrorActionPreference='Stop'; Checkpoint-Computer -Description 'Schennky Atlas' -RestorePointType MODIFY_SETTINGS",
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::fake::Fake;
    use crate::registry::{Hive, RegRead, Val};

    fn change(name: &str, before: Option<u32>, after: u32) -> RegChange {
        RegChange {
            hive: Hive::Hkcu,
            path: "Test".into(),
            name: name.into(),
            before: before.map(Val::Dword),
            after: Some(Val::Dword(after)),
        }
    }

    #[test]
    fn applies_then_undoes_including_deleting_created_values() {
        let reg = Fake::default().with(Hive::Hkcu, "Test", "A", Val::Dword(1));
        let changes = [change("A", Some(1), 0), change("B", None, 5)];
        assert_eq!(apply_registry(&reg, &changes), (Ok(()), true));
        assert_eq!(reg.get(Hive::Hkcu, "Test", "B"), Some(Val::Dword(5)));
        undo_registry(&reg, &changes).unwrap();
        assert_eq!(reg.get(Hive::Hkcu, "Test", "A"), Some(Val::Dword(1)));
        assert_eq!(reg.get(Hive::Hkcu, "Test", "B"), None);
    }

    #[test]
    fn refuses_stale_scan_and_rolls_back_partial_writes() {
        let reg = Fake::default().with(Hive::Hkcu, "Test", "A", Val::Dword(7));
        let (result, touched) = apply_registry(&reg, &[change("A", Some(1), 0)]);
        assert!(result.is_err() && !touched);
        assert_eq!(*reg.writes.borrow(), 0);

        *reg.fail_on.borrow_mut() = Some("B".into());
        let (result, touched) = apply_registry(&reg, &[change("A", Some(7), 0), change("B", None, 1)]);
        assert!(result.is_err() && !touched);
        assert_eq!(reg.get(Hive::Hkcu, "Test", "A"), Some(Val::Dword(7)));
    }

    #[test]
    fn undo_does_not_overwrite_external_changes() {
        let reg = Fake::default().with(Hive::Hkcu, "Test", "A", Val::Dword(9));
        assert!(undo_registry(&reg, &[change("A", Some(1), 0)]).is_err());
        assert_eq!(reg.get(Hive::Hkcu, "Test", "A"), Some(Val::Dword(9)));
    }

    #[test]
    fn dns_inputs_are_validated_before_building_the_script() {
        let ok = dns_script("{1A2B-3C}", &["1.1.1.1".into(), "1.0.0.1".into()]).unwrap();
        assert!(ok.contains("-ServerAddresses @('1.1.1.1','1.0.0.1')"));
        assert!(dns_script("{1A2B}", &[]).unwrap().contains("-ResetServerAddresses"));
        assert!(dns_script("{x}'; rm", &[]).is_err());
        assert!(dns_script("{1A}", &["1.1.1.1'; calc".into()]).is_err());
    }

    #[test]
    fn dns_change_refuses_when_adapter_changed_since_scan() {
        let path = interface_path("{AB}");
        let reg = Fake::default().with(Hive::Hklm, &path, "NameServer", Val::Str("9.9.9.9".into()));
        let change = DnsChange { adapter_guid: "{AB}".into(), adapter: "Ethernet".into(), before: vec![], after: vec!["1.1.1.1".into()] };
        assert!(set_dns(&reg, &change, &change.before, &change.after).unwrap_err().contains("ont changé"));
        let done = Fake::default().with(Hive::Hklm, &path, "NameServer", Val::Str("1.1.1.1".into()));
        assert!(set_dns(&done, &change, &change.before, &change.after).is_ok());
    }

    #[test]
    fn open_targets_are_routed_to_the_right_program() {
        assert_eq!(open_command("perfmon.exe /rel"), ("perfmon.exe".into(), vec!["/rel".into()]));
        assert_eq!(open_command("devmgmt.msc"), ("mmc.exe".into(), vec!["devmgmt.msc".into()]));
        assert_eq!(open_command("ms-settings:display").0, "explorer.exe");
        assert_eq!(open_command(r"C:\Users\x\Downloads").0, "explorer.exe");
        assert_eq!(open_command("https://www.amd.com/x.exe").0, "explorer.exe");
    }

    #[test]
    fn journal_entries_round_trip() {
        let entry = Entry {
            id: "x".into(),
            title: "X".into(),
            applied_at: now(),
            restart: None,
            undo: Undo::Registry(vec![change("A", None, 1)]),
        };
        let json = serde_json::to_string(&[entry.clone()]).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Entry>>(&json).unwrap(), [entry]);
    }
}
