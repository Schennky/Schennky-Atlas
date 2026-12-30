use crate::windows::{run, system_program};
use uuid::Uuid;

pub const BALANCED: Uuid = Uuid::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
pub const PERFORMANCE: Uuid = Uuid::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);
pub const SAVER: Uuid = Uuid::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);

pub struct PowerState {
    pub active: Uuid,
    available: Vec<Uuid>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Change {
    pub before: Uuid,
    pub target: Uuid,
}

pub struct OptionInfo {
    pub change: Change,
    pub risk: &'static str,
    pub impact: &'static str,
}

impl PowerState {
    pub fn choices(&self) -> Vec<OptionInfo> {
        let mut choices = Vec::new();
        if self.active == SAVER && self.available.contains(&BALANCED) {
            choices.push(OptionInfo {
                change: Change {
                    before: self.active,
                    target: BALANCED,
                },
                risk: "Faible : autonomie potentiellement réduite.",
                impact: "Variable : peut lever les limitations du mode économie d’énergie.",
            });
        }
        if matches!(self.active, SAVER | BALANCED) && self.available.contains(&PERFORMANCE) {
            choices.push(OptionInfo {
                change: Change {
                    before: self.active,
                    target: PERFORMANCE,
                },
                risk: "Modéré : consommation, chauffe et bruit potentiellement plus élevés.",
                impact: "Incertain : compare les FPS et la fluidité sur secteur, dans le même jeu.",
            });
        }
        choices
    }
}

pub fn label(id: Uuid) -> String {
    match id {
        BALANCED => "Équilibré".into(),
        PERFORMANCE => "Performances élevées".into(),
        SAVER => "Économie d’énergie".into(),
        _ => format!("Personnalisé ou constructeur ({id})"),
    }
}

fn powercfg(args: &[&str]) -> Result<Vec<u8>, String> {
    run(&system_program("powercfg.exe")?, args)
}

fn ids(output: &[u8]) -> Vec<Uuid> {
    // The GUID starts after the first colon; ignore localized or custom plan names.
    String::from_utf8_lossy(output)
        .lines()
        .filter_map(|line| {
            line.split_once(':')?
                .1
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        })
        .collect()
}

fn active() -> Result<Uuid, String> {
    match ids(&powercfg(&["/getactivescheme"])?).as_slice() {
        [id] => Ok(*id),
        _ => Err("Impossible d’identifier le mode d’alimentation actif.".into()),
    }
}

pub fn scan() -> Result<PowerState, String> {
    let active = active()?;
    let available = ids(&powercfg(&["/list"])?);
    if !available.contains(&active) {
        return Err("La liste des modes ne contient pas le mode actif. Relance le scan.".into());
    }
    Ok(PowerState { active, available })
}

fn set(id: Uuid) -> Result<(), String> {
    powercfg(&["/setactive", &id.to_string()]).map(|_| ())
}

pub fn apply(change: Change) -> (Result<(), String>, Option<Change>) {
    apply_with(change, active, set)
}

fn apply_with(
    change: Change,
    read: impl Fn() -> Result<Uuid, String>,
    write: impl FnOnce(Uuid) -> Result<(), String>,
) -> (Result<(), String>, Option<Change>) {
    match read() {
        Ok(current) if current == change.before => {}
        Ok(_) => {
            return (
                Err("Le mode actif a changé depuis le scan. Relance le scan.".into()),
                None,
            )
        }
        Err(err) => return (Err(err), None),
    }
    // Keep the undo record if a write was attempted but its result could not be verified.
    (
        write(change.target).and_then(|()| verify(change.target, read)),
        Some(change),
    )
}

fn verify(expected: Uuid, read: impl FnOnce() -> Result<Uuid, String>) -> Result<(), String> {
    if read()? != expected {
        return Err("Windows ne confirme pas le mode d’alimentation demandé.".into());
    }
    Ok(())
}

fn restore_with(
    change: Change,
    read: impl Fn() -> Result<Uuid, String>,
    write: impl FnOnce(Uuid) -> Result<(), String>,
) -> Result<(), String> {
    match read()? {
        current if current == change.before => Ok(()),
        current if current == change.target => {
            write(change.before)?;
            verify(change.before, read)
        }
        _ => Err("Le mode actif a été changé ailleurs ; il ne sera pas écrasé.".into()),
    }
}

pub fn restore(change: Change) -> Result<(), String> {
    restore_with(change, active, set)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn refuses_stale_apply_but_retains_undo_after_unverified_write() {
        let change = Change {
            before: SAVER,
            target: BALANCED,
        };
        let (result, undo) = apply_with(
            change,
            || Ok(PERFORMANCE),
            |_| panic!("stale scan must not write"),
        );
        assert!(result.is_err());
        assert!(undo.is_none());

        let (result, undo) = apply_with(
            change,
            || Ok(SAVER),
            |id| {
                assert_eq!(id, BALANCED);
                Ok(())
            },
        );
        assert!(result.is_err());
        assert_eq!(undo.unwrap().before, SAVER);
    }

    #[test]
    fn reads_localized_plans_and_ignores_guids_in_names() {
        let text = format!("Modes (*)\r\nGUID du mode : {SAVER} (nom: {PERFORMANCE}) *\r\nGUID du mode : {BALANCED} (Utilisation normale)");
        assert_eq!(ids(text.as_bytes()), [SAVER, BALANCED]);
    }

    #[test]
    fn only_recommends_installed_plans_without_replacing_custom_plans() {
        let mut state = PowerState {
            active: SAVER,
            available: vec![SAVER, BALANCED],
        };
        let choices = state.choices();
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].change.target, BALANCED);
        state.active = Uuid::nil();
        assert!(state.choices().is_empty());
    }

    #[test]
    fn restores_previous_mode_and_refuses_to_overwrite_an_external_change() {
        let change = Change {
            before: SAVER,
            target: BALANCED,
        };
        let current = Cell::new(BALANCED);
        assert!(restore_with(
            change,
            || Ok(current.get()),
            |id| {
                current.set(id);
                Ok(())
            }
        )
        .is_ok());
        assert_eq!(current.get(), SAVER);
        assert!(restore_with(change, || Ok(SAVER), |_| panic!("already restored")).is_ok());
        assert!(restore_with(change, || Ok(PERFORMANCE), |_| panic!("external change")).is_err());
        assert!(restore_with(change, || Ok(BALANCED), |_| Ok(())).is_err());
    }

    #[test]
    #[ignore = "interroge le PC Windows réel, en lecture seule"]
    fn scans_live_power_plans() {
        scan().unwrap();
    }
}
