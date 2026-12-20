//! État partagé entre le thread de lecture IL2CPP et le menu imgui.

use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct PlayerRow {
    pub name: String,
    pub color: [f32; 4],
    pub role_type: u16,
    pub role_label: String,
    pub is_impostor: bool,
    pub is_dead: bool,
    pub is_local: bool,
    pub pos: [f32; 2],
}

pub struct ToolStatus {
    pub attached: bool,
    pub module_base: usize,
    pub status: String,
    pub players: Vec<PlayerRow>,
    pub logs: Vec<String>,
    pub last_update: Option<Instant>,
}

pub type SharedState = Arc<Mutex<ToolStatus>>;

pub fn new_shared() -> SharedState {
    Arc::new(Mutex::new(ToolStatus {
        attached: false,
        module_base: 0,
        status: "Démarrage du module...".to_string(),
        players: Vec::new(),
        logs: Vec::new(),
        last_update: None,
    }))
}

pub fn log(state: &SharedState, message: impl Into<String>) {
    if let Ok(mut s) = state.lock() {
        s.logs.push(message.into());
        if s.logs.len() > 100 {
            s.logs.remove(0);
        }
    }
}

pub fn set_status(state: &SharedState, status: impl Into<String>) {
    if let Ok(mut s) = state.lock() {
        let status = status.into();
        if s.status != status {
            s.status = status;
        }
    }
}

pub fn set_attached(state: &SharedState, attached: bool, module_base: usize, status: &str) {
    if let Ok(mut s) = state.lock() {
        s.attached = attached;
        s.module_base = module_base;
        s.status = status.to_string();
    }
}

pub fn set_players(state: &SharedState, players: Vec<PlayerRow>) {
    if let Ok(mut s) = state.lock() {
        s.players = players;
        s.last_update = Some(Instant::now());
    }
}

/// Nom lisible d'un `AmongUs.GameOptions.RoleTypes`.
pub fn role_label(role: u16) -> &'static str {
    match role {
        0 => "Équipier",
        1 => "Impostor",
        2 => "Scientifique",
        3 => "Ingénieur",
        4 => "Ange Gardien",
        5 => "Métamorphe",
        6 => "Fantôme équipier",
        7 => "Fantôme impostor",
        8 => "Fêtard",
        9 => "Phantom",
        10 => "Traqueur",
        12 => "Détective",
        18 => "Vipère",
        19 => "Juge",
        21 => "Guide spirituel",
        _ => "Inconnu",
    }
}

/// Repli quand `RoleBehaviour.TeamType` n'est pas disponible.
pub fn is_impostor_role(role: u16) -> bool {
    matches!(role, 1 | 5 | 7 | 9 | 18)
}
