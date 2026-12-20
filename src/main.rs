//! Injecteur : charge la DLL du menu dans Among Us.
//!
//! Usage :
//!   among_us_injector.exe                (cherche Among Us.exe et injecte among_us.dll)
//!   among_us_injector.exe --pid 1234     (injecte dans un PID précis)
//!   among_us_injector.exe --dll chemin   (DLL personnalisée)

use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_target(true)
        .with_max_level(tracing::Level::INFO)
        .init();

    let mut pid: Option<u32> = None;
    let mut dll: Option<PathBuf> = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--pid" => {
                pid = Some(
                    args.next()
                        .context("--pid attend un identifiant de processus")?
                        .parse()
                        .context("PID invalide")?,
                );
            }
            "--dll" => {
                dll = Some(PathBuf::from(
                    args.next().context("--dll attend un chemin")?,
                ));
            }
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            other => return Err(anyhow!("argument inconnu : {other}")),
        }
    }

    let pid = match pid {
        Some(pid) => pid,
        None => among_us::win::find_process("Among Us.exe")
            .ok_or_else(|| anyhow!("Among Us n'est pas lancé (ou utilise --pid)"))?,
    };

    let dll = match dll {
        Some(dll) => dll,
        None => {
            let exe = std::env::current_exe()?;
            let dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
            dir.join("among_us.dll")
        }
    };

    println!("Injection de {} dans le PID {pid}...", dll.display());
    among_us::win::inject(pid, &dll)?;
    println!("DLL injectée. Appuie sur Shift gauche pour ouvrir le menu zvelt amongus.");
    Ok(())
}

fn print_help() {
    println!("zvelt amongus - injecteur");
    println!();
    println!("  among_us_injector.exe                 cherche Among Us et injecte among_us.dll");
    println!("  among_us_injector.exe --pid <PID>     injecte dans un processus précis");
    println!("  among_us_injector.exe --dll <chemin>  utilise une autre DLL");
}
