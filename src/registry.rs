use serde::{Deserialize, Serialize};
use std::io;
use winreg::enums::*;
use winreg::types::FromRegValue;
use winreg::{RegKey, RegValue};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Hive {
    Hkcu,
    Hklm,
}

impl Hive {
    pub fn name(self) -> &'static str {
        match self {
            Hive::Hkcu => "HKCU",
            Hive::Hklm => "HKLM",
        }
    }

    fn root(self) -> RegKey {
        RegKey::predef(match self {
            Hive::Hkcu => HKEY_CURRENT_USER,
            Hive::Hklm => HKEY_LOCAL_MACHINE,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Val {
    Dword(u32),
    Qword(u64),
    Str(String),
    Binary(Vec<u8>),
}

impl std::fmt::Display for Val {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Val::Dword(v) => write!(f, "{v} (0x{v:X})"),
            Val::Qword(v) => write!(f, "{v}"),
            Val::Str(s) => write!(f, "\"{s}\""),
            Val::Binary(b) => {
                for byte in b {
                    write!(f, "{byte:02X} ")?;
                }
                Ok(())
            }
        }
    }
}

pub fn show(value: &Option<Val>) -> String {
    value
        .as_ref()
        .map_or_else(|| "absent (défaut Windows)".into(), ToString::to_string)
}

pub trait RegRead {
    fn get(&self, hive: Hive, path: &str, name: &str) -> Option<Val>;
    fn values(&self, hive: Hive, path: &str) -> Vec<(String, Val)>;
    fn subkeys(&self, hive: Hive, path: &str) -> Vec<String>;
}

pub trait RegWrite: RegRead {
    /// `None` deletes the value.
    fn set(&self, hive: Hive, path: &str, name: &str, value: Option<&Val>) -> Result<(), String>;
}

pub struct Live;

fn decode(value: &RegValue) -> Option<Val> {
    match value.vtype {
        REG_DWORD => u32::from_reg_value(value).ok().map(Val::Dword),
        REG_QWORD => u64::from_reg_value(value).ok().map(Val::Qword),
        REG_SZ | REG_EXPAND_SZ => String::from_reg_value(value).ok().map(Val::Str),
        REG_BINARY => Some(Val::Binary(value.bytes.clone())),
        _ => None,
    }
}

fn describe(err: io::Error, hive: Hive, path: &str) -> String {
    if err.kind() == io::ErrorKind::PermissionDenied {
        format!(
            "Accès refusé à {}\\{path} : relance l’application en administrateur.",
            hive.name()
        )
    } else {
        format!("{}\\{path} : {err}", hive.name())
    }
}

impl RegRead for Live {
    fn get(&self, hive: Hive, path: &str, name: &str) -> Option<Val> {
        let key = hive.root().open_subkey_with_flags(path, KEY_READ).ok()?;
        decode(&key.get_raw_value(name).ok()?)
    }

    fn values(&self, hive: Hive, path: &str) -> Vec<(String, Val)> {
        let Ok(key) = hive.root().open_subkey_with_flags(path, KEY_READ) else {
            return Vec::new();
        };
        key.enum_values()
            .filter_map(Result::ok)
            .filter_map(|(name, value)| Some((name, decode(&value)?)))
            .collect()
    }

    fn subkeys(&self, hive: Hive, path: &str) -> Vec<String> {
        let Ok(key) = hive.root().open_subkey_with_flags(path, KEY_READ) else {
            return Vec::new();
        };
        key.enum_keys().filter_map(Result::ok).collect()
    }
}

impl RegWrite for Live {
    fn set(&self, hive: Hive, path: &str, name: &str, value: Option<&Val>) -> Result<(), String> {
        let Some(value) = value else {
            let key = match hive.root().open_subkey_with_flags(path, KEY_SET_VALUE) {
                Ok(key) => key,
                Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(err) => return Err(describe(err, hive, path)),
            };
            return match key.delete_value(name) {
                Err(err) if err.kind() != io::ErrorKind::NotFound => Err(describe(err, hive, path)),
                _ => Ok(()),
            };
        };
        let (key, _) = hive
            .root()
            .create_subkey_with_flags(path, KEY_SET_VALUE)
            .map_err(|err| describe(err, hive, path))?;
        match value {
            Val::Dword(v) => key.set_value(name, v),
            Val::Qword(v) => key.set_value(name, v),
            Val::Str(s) => key.set_value(name, s),
            Val::Binary(b) => key.set_raw_value(
                name,
                &RegValue {
                    bytes: b.clone(),
                    vtype: REG_BINARY,
                },
            ),
        }
        .map_err(|err| describe(err, hive, path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{apply_registry, undo_registry};
    use crate::checks::RegChange;

    #[test]
    #[ignore = "écrit puis supprime une clé de test HKCU\\Software\\SchennkyAtlasTest"]
    fn live_registry_apply_and_undo_on_scratch_key() {
        const PATH: &str = r"Software\SchennkyAtlasTest";
        let change = |name: &str, after: Val| RegChange {
            hive: Hive::Hkcu,
            path: PATH.into(),
            name: name.into(),
            before: None,
            after: Some(after),
        };
        let changes = [
            change("D", Val::Dword(0xFFFF_FFFF)),
            change("S", Val::Str("High".into())),
            change("B", Val::Binary(crate::modules::diagnostics::STARTUP_DISABLED.to_vec())),
        ];
        assert_eq!(apply_registry(&Live, &changes), (Ok(()), true));
        assert_eq!(Live.values(Hive::Hkcu, PATH).len(), 3);
        undo_registry(&Live, &changes).unwrap();
        assert!(Live.values(Hive::Hkcu, PATH).is_empty());
        Hive::Hkcu.root().delete_subkey(PATH).unwrap();
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    type Key = (Hive, String, String);

    #[derive(Default)]
    pub struct Fake {
        pub data: RefCell<BTreeMap<Key, Val>>,
        pub fail_on: RefCell<Option<String>>,
        pub writes: RefCell<usize>,
    }

    impl Fake {
        pub fn with(self, hive: Hive, path: &str, name: &str, value: Val) -> Self {
            self.data
                .borrow_mut()
                .insert((hive, path.to_lowercase(), name.into()), value);
            self
        }
    }

    impl RegRead for Fake {
        fn get(&self, hive: Hive, path: &str, name: &str) -> Option<Val> {
            self.data
                .borrow()
                .get(&(hive, path.to_lowercase(), name.into()))
                .cloned()
        }

        fn values(&self, hive: Hive, path: &str) -> Vec<(String, Val)> {
            let path = path.to_lowercase();
            self.data
                .borrow()
                .iter()
                .filter(|((h, p, _), _)| *h == hive && *p == path)
                .map(|((_, _, n), v)| (n.clone(), v.clone()))
                .collect()
        }

        fn subkeys(&self, hive: Hive, path: &str) -> Vec<String> {
            let prefix = format!("{}\\", path.to_lowercase());
            let mut keys: Vec<String> = self
                .data
                .borrow()
                .keys()
                .filter(|(h, p, _)| *h == hive && p.starts_with(&prefix))
                .filter_map(|(_, p, _)| p[prefix.len()..].split('\\').next().map(String::from))
                .collect();
            keys.dedup();
            keys
        }
    }

    impl RegWrite for Fake {
        fn set(&self, hive: Hive, path: &str, name: &str, value: Option<&Val>) -> Result<(), String> {
            if self.fail_on.borrow().as_deref() == Some(name) {
                return Err(format!("écriture refusée : {name}"));
            }
            *self.writes.borrow_mut() += 1;
            let key = (hive, path.to_lowercase(), name.to_string());
            match value {
                Some(v) => self.data.borrow_mut().insert(key, v.clone()),
                None => self.data.borrow_mut().remove(&key),
            };
            Ok(())
        }
    }
}
