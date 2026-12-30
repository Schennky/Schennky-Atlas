use std::io;
use std::os::windows::process::CommandExt;
use std::process::Command;

pub fn run(program: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = Command::new(program)
        .args(args)
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .map_err(|err| format!("{program} : {err}"))?;

    if output.status.success() {
        return Ok(output.stdout);
    }

    let message = if output.stderr.is_empty() {
        &output.stdout
    } else {
        &output.stderr
    };
    Err(format!(
        "{program} : {}. {}",
        output.status,
        String::from_utf8_lossy(message).trim()
    ))
}

pub fn system_program(path: &str) -> Result<String, String> {
    let root = std::env::var("SystemRoot").map_err(|err| format!("SystemRoot : {err}"))?;
    let path = std::path::Path::new(&root).join("System32").join(path);
    if !path.is_absolute() {
        return Err(
            io::Error::new(io::ErrorKind::InvalidInput, "SystemRoot non absolu").to_string(),
        );
    }
    Ok(path.to_string_lossy().into_owned())
}
