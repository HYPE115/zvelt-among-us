//! Point d'entrée de la DLL injectée dans Among Us.
//!
//! `DllMain` démarre :
//! - le thread qui lit l'état du jeu via l'API IL2CPP,
//! - le hook de `IDXGISwapChain::Present` qui dessine le menu imgui directement
//!   dans la fenêtre du jeu.

pub mod d3d11;
pub mod il2cpp;
pub mod menu;
pub mod module;
pub mod render;
pub mod state;
pub mod win;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static STARTED: AtomicBool = AtomicBool::new(false);

const DLL_PROCESS_ATTACH: u32 = 1;

#[no_mangle]
pub extern "system" fn DllMain(
    module: *mut core::ffi::c_void,
    reason: u32,
    _reserved: *mut core::ffi::c_void,
) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        if STARTED.swap(true, Ordering::SeqCst) {
            return 1;
        }
        unsafe {
            win::DisableThreadLibraryCalls(module);
        }
        std::thread::spawn(boot);
    }
    1
}

fn boot() {
    init_file_logging();
    tracing::info!("zvelt amongus loaded into process");

    let shared = state::new_shared();
    state::log(&shared, "DLL loaded into Among Us.");
    state::log(&shared, "Press LEFT SHIFT to toggle the menu.");

    {
        let shared = shared.clone();
        std::thread::spawn(move || monitor(shared));
    }

    match render::install_present_hook(shared.clone()) {
        Ok(()) => {
            tracing::info!("Present hook installed");
            state::log(&shared, "Present hook installed.");
        }
        Err(e) => {
            tracing::error!("Present hook: {e}");
            state::log(&shared, format!("Present hook failed: {e}"));
        }
    }

    // Hooks des fonctions du jeu (full bright / max FOV).
    if let Some(base) = unsafe { win::module_base("GameAssembly.dll") } {
        let base = base as usize;
        unsafe {
            match module::full_bright::install(base) {
                Ok(()) => {
                    tracing::info!("Full bright hook installed");
                    state::log(&shared, "Full bright hook installed.");
                }
                Err(e) => {
                    tracing::error!("Full bright hook: {e}");
                    state::log(&shared, format!("Full bright hook failed: {e}"));
                }
            }
            match module::max_fov::install(base) {
                Ok(()) => {
                    tracing::info!("Max FOV hook installed");
                    state::log(&shared, "Max FOV hook installed.");
                }
                Err(e) => {
                    tracing::error!("Max FOV hook: {e}");
                    state::log(&shared, format!("Max FOV hook failed: {e}"));
                }
            }
        }
    }
}

fn init_file_logging() {
    let path = std::env::temp_dir().join("among_us_tool.log");
    let _ = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_target(true)
        .with_max_level(tracing::Level::INFO)
        .with_writer(move || {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
                .expect("could not open the log file")
        })
        .try_init();
}

/// Boucle de lecture de l'état du jeu (250 ms).
fn monitor(shared: state::SharedState) {
    let mut reader: Option<il2cpp::AmongUs> = None;
    let mut cache = il2cpp::PlayerCache::new();

    loop {
        if reader.is_none() {
            match unsafe { il2cpp::AmongUs::attach() } {
                Ok(game) => {
                    let base = game.module_base;
                    tracing::info!("IL2CPP attached, GameAssembly @ 0x{base:X}");
                    state::log(&shared, format!("IL2CPP attached (GameAssembly @ 0x{base:X})."));
                    state::log(&shared, format!("Reader : {}", game.readiness()));
                    tracing::info!("Lecteur : {}", game.readiness());
                    state::set_attached(
                        &shared,
                        true,
                        base,
                        "IL2CPP attached - waiting for players.",
                    );
                    reader = Some(game);
                }
                Err(e) => {
                    state::set_status(&shared, format!("Waiting for game : {e}"));
                }
            }
        }

        if let Some(game) = reader.as_ref() {
            let players = unsafe { game.players(&mut cache) };
            let count = players.len();
            let local_dead = players
                .iter()
                .find(|p| p.is_local)
                .map(|p| p.is_dead)
                .unwrap_or(false);
            crate::module::full_bright::set_local_dead(local_dead);
            state::set_players(&shared, players);
            if count == 0 {
                state::set_status(&shared, "Attached - waiting for a match...");
            } else {
                state::set_status(&shared, format!("Match detected : {count} player(s)."));
            }
        }

        std::thread::sleep(Duration::from_millis(16));
    }
}
