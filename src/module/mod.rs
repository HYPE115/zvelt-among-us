//! Modules du menu (un fichier par module) et registre utilisé par le GUI.
//!
//! Chaque fichier est déclaré ici : les modules marqués `Soon` n'ont pas
//! encore d'implémentation de leurs fonctions de jeu.

pub mod anti_cheat;
pub mod anti_vote;
pub mod auto_repair;
pub mod ban_player;
pub mod choose_role;
pub mod config_manager;
pub mod config_system;
pub mod console;
pub mod dead_body_esp;
pub mod door_control;
pub mod esp;
pub mod event_handler;
pub mod force_end;
pub mod force_start;
pub mod freecam;
pub mod full_bright;
pub mod game_hooks;
pub mod game_manager;
pub mod ghost_esp;
pub mod god_mode;
pub mod harmony;
pub mod hotkeys;
pub mod il2cpp_interop;
pub mod imgui;
pub mod impostor_finder;
pub mod instant_kill;
pub mod kick_player;
pub mod kill_cooldown;
pub mod kill_distance;
pub mod lights_control;
pub mod lobby_settings;
pub mod logger;
pub mod map_teleport;
pub mod max_fov;
pub mod memory_manager;
pub mod minimap;
pub mod no_clip;
pub mod notifications;
pub mod offset_manager;
pub mod panic_button;
pub mod player_clone;
pub mod player_esp;
pub mod player_follow;
pub mod player_freeze;
pub mod player_information;
pub mod player_list;
pub mod player_manager;
pub mod player_morph;
pub mod player_revive;
pub mod player_teleport;
pub mod player_tracker;
pub mod role_esp;
pub mod role_manager;
pub mod roles;
pub mod rpc_handler;
pub mod sabotage_control;
pub mod search_bar;
pub mod speed_hack;
pub mod tabs;
pub mod task_bypass;
pub mod task_esp;
pub mod task_manager;
pub mod theme_manager;
pub mod tracer;
pub mod unlock_roles;
pub mod vent_control;
pub mod vent_esp;
pub mod vent_teleport;
pub mod vote_manager;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Player,
    Esp,
    World,
    Other,
}

impl Category {
    pub fn name(self) -> &'static str {
        match self {
            Category::Player => "Player",
            Category::Esp => "ESP",
            Category::World => "World",
            Category::Other => "Other",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ModuleState {
    /// Toujours actif (infrastructure déjà branchée).
    Active,
    /// Case à cocher fonctionnelle.
    Toggle,
    /// Prévu, pas encore implémenté.
    Soon,
}

pub struct ModuleInfo {
    pub id: &'static str,
    pub category: Category,
    pub state: ModuleState,
}

pub const MODULES: &[ModuleInfo] = &[
    ModuleInfo { id: "anti_cheat", category: Category::Other, state: ModuleState::Soon },
    ModuleInfo { id: "anti_vote", category: Category::Player, state: ModuleState::Toggle },
    ModuleInfo { id: "auto_repair", category: Category::World, state: ModuleState::Soon },
    ModuleInfo { id: "ban_player", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "choose_role", category: Category::Player, state: ModuleState::Toggle },
    ModuleInfo { id: "config_manager", category: Category::Other, state: ModuleState::Soon },
    ModuleInfo { id: "config_system", category: Category::Other, state: ModuleState::Soon },
    ModuleInfo { id: "console", category: Category::Other, state: ModuleState::Soon },
    ModuleInfo { id: "dead_body_esp", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "door_control", category: Category::World, state: ModuleState::Soon },
    ModuleInfo { id: "esp", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "event_handler", category: Category::World, state: ModuleState::Active },
    ModuleInfo { id: "force_end", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "force_start", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "freecam", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "full_bright", category: Category::World, state: ModuleState::Toggle },
    ModuleInfo { id: "game_hooks", category: Category::World, state: ModuleState::Active },
    ModuleInfo { id: "game_manager", category: Category::World, state: ModuleState::Soon },
    ModuleInfo { id: "ghost_esp", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "god_mode", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "harmony", category: Category::World, state: ModuleState::Soon },
    ModuleInfo { id: "hotkeys", category: Category::Other, state: ModuleState::Active },
    ModuleInfo { id: "il2cpp_interop", category: Category::World, state: ModuleState::Active },
    ModuleInfo { id: "imgui", category: Category::Other, state: ModuleState::Active },
    ModuleInfo { id: "impostor_finder", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "instant_kill", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "kick_player", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "kill_cooldown", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "kill_distance", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "lights_control", category: Category::World, state: ModuleState::Soon },
    ModuleInfo { id: "lobby_settings", category: Category::World, state: ModuleState::Soon },
    ModuleInfo { id: "logger", category: Category::Other, state: ModuleState::Active },
    ModuleInfo { id: "map_teleport", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "max_fov", category: Category::World, state: ModuleState::Toggle },
    ModuleInfo { id: "memory_manager", category: Category::World, state: ModuleState::Active },
    ModuleInfo { id: "minimap", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "no_clip", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "notifications", category: Category::Other, state: ModuleState::Active },
    ModuleInfo { id: "offset_manager", category: Category::World, state: ModuleState::Active },
    ModuleInfo { id: "panic_button", category: Category::Other, state: ModuleState::Soon },
    ModuleInfo { id: "player_clone", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "player_esp", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "player_follow", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "player_freeze", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "player_information", category: Category::Player, state: ModuleState::Active },
    ModuleInfo { id: "player_list", category: Category::Player, state: ModuleState::Active },
    ModuleInfo { id: "player_manager", category: Category::World, state: ModuleState::Soon },
    ModuleInfo { id: "player_morph", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "player_revive", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "player_teleport", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "player_tracker", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "role_esp", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "role_manager", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "roles", category: Category::Player, state: ModuleState::Active },
    ModuleInfo { id: "rpc_handler", category: Category::World, state: ModuleState::Soon },
    ModuleInfo { id: "sabotage_control", category: Category::World, state: ModuleState::Soon },
    ModuleInfo { id: "search_bar", category: Category::Other, state: ModuleState::Soon },
    ModuleInfo { id: "speed_hack", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "tabs", category: Category::Other, state: ModuleState::Active },
    ModuleInfo { id: "task_bypass", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "task_esp", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "task_manager", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "theme_manager", category: Category::Other, state: ModuleState::Soon },
    ModuleInfo { id: "tracer", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "unlock_roles", category: Category::Player, state: ModuleState::Soon },
    ModuleInfo { id: "vent_control", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "vent_esp", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "vent_teleport", category: Category::Esp, state: ModuleState::Soon },
    ModuleInfo { id: "vote_manager", category: Category::Player, state: ModuleState::Soon },
];

/// Modules activés par défaut (toggles).
pub fn default_enabled(id: &str) -> bool {
    matches!(
        id, "roles"
    )
}

/// Nom lisible d'un identifiant : `speed_hack` -> `Speed Hack`.
pub fn pretty(id: &str) -> String {
    let mut out = String::new();
    for word in id.split('_') {
        let word = match word {
            "il2cpp" => "IL2CPP",
            "rpc" => "RPC",
            "esp" => "ESP",
            "o2" => "O2",
            "imgui" => "ImGui",
            other => other,
        };
        if !out.is_empty() {
            out.push(' ');
        }
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

/// Fonctionnalités qui n'ont d'effet réel que si on est l'hôte de la partie.
pub fn host_only(id: &str) -> bool {
    matches!(
        id,
        "anti_vote"
            | "force_start"
            | "force_end"
            | "kick_player"
            | "ban_player"
            | "lobby_settings"
            | "role_manager"
            | "task_manager"
            | "vote_manager"
    )
}
