//! Interface du menu interne (imgui), rendue directement dans Among Us.
//!
//! Tous les libellés sont en anglais, avec les onglets Player / ESP / World /
//! Other à gauche.

use crate::module::{
    default_enabled, pretty, Category, ModuleInfo, ModuleState, MODULES,
};
use crate::state::{PlayerRow, SharedState};
use imgui::*;
use std::collections::HashMap;

const C_TEXT: [u8; 4] = [230, 235, 245, 255];
const C_DIM: [u8; 4] = [140, 150, 175, 255];
const C_GREEN: [u8; 4] = [80, 220, 120, 255];
const C_RED: [u8; 4] = [240, 70, 70, 255];
const C_YELLOW: [u8; 4] = [250, 220, 60, 255];
const C_ORANGE: [u8; 4] = [255, 165, 60, 255];

fn cf(c: [u8; 4]) -> [f32; 4] {
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
        c[3] as f32 / 255.0,
    ]
}

fn colf(c: [f32; 4]) -> ImColor32 {
    ImColor32::from_rgba_f32s(c[0], c[1], c[2], c[3])
}

fn col(c: [u8; 4]) -> ImColor32 {
    ImColor32::from_rgba(c[0], c[1], c[2], c[3])
}

fn dist2(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    (dx * dx + dy * dy).sqrt()
}

// Palette Among Us pour retrouver le nom d'une couleur à partir de ses canaux.
const AU_COLORS: [(&str, [u8; 3]); 12] = [
    ("Red", [197, 17, 17]),
    ("Blue", [19, 46, 209]),
    ("Green", [17, 127, 45]),
    ("Pink", [237, 84, 186]),
    ("Orange", [239, 125, 13]),
    ("Yellow", [245, 245, 87]),
    ("Black", [53, 57, 60]),
    ("White", [226, 230, 236]),
    ("Purple", [107, 47, 187]),
    ("Brown", [113, 73, 30]),
    ("Cyan", [56, 203, 222]),
    ("Lime", [80, 207, 66]),
];

fn color_name(c: [f32; 4]) -> &'static str {
    let rgb = [c[0] * 255.0, c[1] * 255.0, c[2] * 255.0];
    let dist = |p: [u8; 3]| {
        let dr = rgb[0] - p[0] as f32;
        let dg = rgb[1] - p[1] as f32;
        let db = rgb[2] - p[2] as f32;
        dr * dr + dg * dg + db * db
    };
    AU_COLORS
        .iter()
        .min_by(|a, b| {
            dist(a.1)
                .partial_cmp(&dist(b.1))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(name, _)| *name)
        .unwrap_or("?")
}

pub struct Prefs {
    pub tab: usize,
    pub reveal_roles: bool,
    pub show_dead: bool,
    pub only_impostors: bool,
    pub color_names: bool,
    pub show_log: bool,
    pub radar_range: f32,
    // ESP in-world
    pub esp_players: bool,
    pub esp_boxes: bool,
    pub esp_names: bool,
    pub esp_roles: bool,
    pub esp_distance: bool,
    pub esp_tracers: bool,
    pub esp_role_colors: bool,
    pub close_requested: bool,
    pub fov_size: f32,
    /// État des modules (case cochée), indexé par identifiant.
    pub enabled: HashMap<&'static str, bool>,
}

impl Prefs {
    pub fn module(&mut self, id: &'static str) -> &mut bool {
        self.enabled.entry(id).or_insert(false)
    }

    pub fn module_on(&self, id: &str) -> bool {
        // Un module `Active` (infrastructure) est toujours considéré actif.
        if let Some(m) = MODULES.iter().find(|m| m.id == id) {
            if m.state == ModuleState::Active {
                return true;
            }
        }
        self.enabled.get(id).copied().unwrap_or(false)
    }
}

impl Default for Prefs {
    fn default() -> Self {
        let mut enabled = HashMap::new();
        for m in MODULES {
            enabled.insert(
                m.id,
                m.state == ModuleState::Toggle && default_enabled(m.id),
            );
        }
        Self {
            tab: 0,
            reveal_roles: true,
            show_dead: true,
            only_impostors: false,
            color_names: true,
            show_log: true,
            radar_range: 500.0,
            esp_players: false,
            esp_boxes: true,
            esp_names: true,
            esp_roles: true,
            esp_distance: true,
            esp_tracers: false,
            esp_role_colors: true,
            close_requested: false,
            fov_size: 12.0,
            enabled,
        }
    }
}

#[derive(Default)]
struct Snapshot {
    attached: bool,
    module_base: usize,
    status: String,
    players: Vec<PlayerRow>,
    logs: Vec<String>,
}

fn snapshot(state: &SharedState) -> Snapshot {
    match state.lock() {
        Ok(s) => Snapshot {
            attached: s.attached,
            module_base: s.module_base,
            status: s.status.clone(),
            players: s.players.clone(),
            logs: s.logs.clone(),
        },
        Err(_) => Snapshot::default(),
    }
}

const TABS: [&str; 5] = ["Player", "Role", "Visual", "World", "Other"];

/// Dessine l'ESP (même sans menu ouvert) puis le menu si demandé.
pub fn draw(ui: &Ui, state: &SharedState, prefs: &mut Prefs, show_menu: bool) {
    let snap = snapshot(state);
    draw_esp(ui, prefs, &snap);
    if !show_menu {
        return;
    }
    let display = ui.io().display_size;

    // 1/4 de l'écran : la moitié en largeur et en hauteur. L'utilisateur peut
    // déplacer et redimensionner la fenêtre (Condition::FirstUseEver).
    let size = [display[0] * 0.5, display[1] * 0.5];

    ui.window("zvelt amongus###main")
        .position([display[0] * 0.25, display[1] * 0.25], Condition::FirstUseEver)
        .size(size, Condition::FirstUseEver)
        .size_constraints([420.0, 300.0], [f32::MAX, f32::MAX])
        .bg_alpha(0.70)
        .flags(
            WindowFlags::NO_COLLAPSE
                | WindowFlags::NO_SCROLLBAR
                | WindowFlags::NO_SAVED_SETTINGS,
        )
        .build(|| {
            let content_h = (ui.content_region_avail()[1] - 34.0).max(100.0);

            ui.child_window("##tabs")
                .size([130.0, content_h])
                .build(|| {
                    for (i, name) in TABS.iter().enumerate() {
                        if ui
                            .selectable_config(*name)
                            .selected(prefs.tab == i)
                            .build()
                        {
                            prefs.tab = i;
                        }
                    }
                });

            ui.same_line();

            ui.child_window("##content")
                .size([0.0, content_h])
                .build(|| match prefs.tab {
                    0 => player_tab(ui, prefs, &snap),
                    1 => role_tab(ui, &snap),
                    2 => visual_tab(ui, prefs, &snap),
                    3 => world_tab(ui, prefs, &snap),
                    _ => other_tab(ui, prefs, &snap),
                });

            ui.separator();
            let p = ui.cursor_screen_pos();
            let dl = ui.get_window_draw_list();
            draw_bean(&dl, [p[0] + 10.0, p[1] + 10.0], 8.0, [56, 203, 222, 255]);
            ui.dummy([26.0, 22.0]);
            ui.same_line();
            ui.text_colored(
                cf(if snap.attached { C_GREEN } else { C_ORANGE }),
                if snap.attached { "attached" } else { "waiting" },
            );
            ui.same_line();
            ui.text_colored(
                cf(C_DIM),
                format!("- {} player(s) - {}", snap.players.len(), snap.status),
            );
            ui.same_line_with_pos((ui.window_content_region_max()[0] - 110.0).max(0.0));
            if ui.button("Hide (Shift)") {
                prefs.close_requested = true;
            }
        });
}

/// ESP "in-world" : positionne les joueurs à l'écran avec la même projection
/// orthographique que AmongUsMenu (caméra centrée sur le joueur local).
fn draw_esp(ui: &Ui, prefs: &Prefs, snap: &Snapshot) {
    if !prefs.esp_players {
        return;
    }
    let Some(local) = snap.players.iter().find(|p| p.is_local) else {
        return;
    };
    let display = ui.io().display_size;
    let view = display[1] / 6.0; // orthographicSize 3 -> hauteur / 6
    let center = [display[0] * 0.5, display[1] * 0.5];
    let scale = display[1] / 1080.0;

    ui.window("##esp_overlay")
        .position([0.0, 0.0], Condition::Always)
        .size(display, Condition::Always)
        .bg_alpha(0.0)
        .flags(
            WindowFlags::NO_BACKGROUND
                | WindowFlags::NO_INPUTS
                | WindowFlags::NO_TITLE_BAR
                | WindowFlags::NO_MOVE
                | WindowFlags::NO_RESIZE
                | WindowFlags::NO_COLLAPSE
                | WindowFlags::NO_SCROLLBAR
                | WindowFlags::NO_SAVED_SETTINGS
                | WindowFlags::NO_NAV,
        )
        .build(|| {
            let dl = ui.get_window_draw_list();
            for p in snap.players.iter().filter(|p| !p.is_local) {
                if p.is_dead && !prefs.show_dead {
                    continue;
                }
                if prefs.only_impostors && !p.is_impostor {
                    continue;
                }

                let d = [p.pos[0] - local.pos[0], p.pos[1] - local.pos[1]];
                let sp = [center[0] + d[0] * view, center[1] - d[1] * view];
                if sp[0] < -160.0
                    || sp[0] > display[0] + 160.0
                    || sp[1] < -160.0
                    || sp[1] > display[1] + 160.0
                {
                    continue;
                }

                let distance = (d[0] * d[0] + d[1] * d[1]).sqrt();
                let color = if prefs.esp_role_colors {
                    if p.is_impostor {
                        col(C_RED)
                    } else {
                        col(C_GREEN)
                    }
                } else {
                    colf(p.color)
                };

                let box_w = 35.0 * scale;
                let box_h = 120.0 * scale;
                let top = [sp[0], sp[1] - box_h];

                if prefs.esp_boxes {
                    dl.add_rect([top[0] - box_w, top[1]], [sp[0] + box_w, sp[1]], color)
                        .thickness(2.0)
                        .rounding(2.0)
                        .build();
                }

                let mut text_y = top[1] - 15.0;
                if prefs.esp_names {
                    dl.add_text([sp[0] - box_w, text_y], col(C_TEXT), &p.name);
                    text_y -= 14.0;
                }
                if prefs.esp_roles && prefs.reveal_roles {
                    dl.add_text([sp[0] - box_w, text_y], color, &p.role_label);
                }
                if prefs.esp_distance {
                    dl.add_text(
                        [sp[0] - box_w, sp[1] + 4.0],
                        color,
                        format!("[{distance:.0}m]"),
                    );
                }
                if prefs.esp_tracers {
                    dl.add_line(center, sp, color).thickness(1.0).build();
                }
            }
        });
}

pub fn sync_modules(prefs: &mut Prefs) {
    prefs.reveal_roles = prefs.module_on("roles");
    prefs.esp_players = prefs.module_on("player_esp");
    prefs.esp_roles = prefs.module_on("role_esp");
    prefs.esp_tracers = prefs.module_on("tracer");
    prefs.show_dead = prefs.module_on("ghost_esp");

    crate::module::full_bright::set_enabled(prefs.module_on("full_bright"));
    crate::module::max_fov::set_enabled(prefs.module_on("max_fov"));
    crate::module::max_fov::set_size(prefs.fov_size);
}

fn modules_section(ui: &Ui, prefs: &mut Prefs, category: Category) {
    ui.text_colored(cf(C_DIM), "MODULES");
    let mut planned: Vec<&ModuleInfo> = Vec::new();

    for m in MODULES.iter().filter(|m| m.category == category) {
        match m.state {
            ModuleState::Active => {
                ui.text_colored(cf(C_GREEN), format!("{}  [active]", pretty(m.id)));
            }
            ModuleState::Toggle => {
                let value = prefs.module(m.id);
                ui.checkbox(pretty(m.id), value);
            }
            ModuleState::Soon => planned.push(m),
        }
    }

    if !planned.is_empty() {
        if ui.collapsing_header(
            format!("Planned ({})###planned_{}", planned.len(), category.name()),
            TreeNodeFlags::empty(),
        ) {
            for m in planned {
                let _disabled = ui.begin_disabled(true);
                let mut off = false;
                ui.checkbox(format!("{} (soon)", pretty(m.id)), &mut off);
            }
        }
    }
    ui.separator();
}

fn player_tab(ui: &Ui, prefs: &mut Prefs, snap: &Snapshot) {
    ui.dummy([0.0, 2.0]);
    ui.text_colored(cf(C_RED), "PLAYER");
    ui.separator();

    match snap.players.iter().find(|p| p.is_local) {
        Some(p) => {
            ui.text(format!("Name : {}", p.name));
            if prefs.reveal_roles {
                ui.text_colored(
                    cf(if p.is_impostor { C_RED } else { C_GREEN }),
                    format!("Role : {}", p.role_label),
                );
                ui.text_colored(
                    cf(if p.is_impostor { C_RED } else { C_GREEN }),
                    format!("Team : {}", if p.is_impostor { "IMPOSTOR" } else { "Crewmate" }),
                );
            } else {
                ui.text_colored(cf(C_DIM), "Role : ???");
                ui.text_colored(cf(C_DIM), "Team : ???");
            }
            ui.text(format!(
                "Status : {}",
                if p.is_dead { "dead (ghost)" } else { "alive" }
            ));
        }
        None => {
            ui.text_colored(cf(C_DIM), "Local player not found - join a game.");
        }
    }

    ui.separator();
    let alive = snap.players.iter().filter(|p| !p.is_dead).count();
    ui.text(format!(
        "Players : {}    alive : {}    dead : {}",
        snap.players.len(),
        alive,
        snap.players.len() - alive
    ));

    let impostors: Vec<&PlayerRow> =
        snap.players.iter().filter(|p| p.is_impostor).collect();
    if prefs.reveal_roles {
        ui.text_colored(cf(C_RED), format!("Impostors detected : {}", impostors.len()));
        for p in impostors {
            ui.text_colored(p.color, format!("- {}", p.name));
        }
    } else {
        ui.text_colored(cf(C_DIM), "Impostors hidden.");
    }

    ui.separator();
    modules_section(ui, prefs, Category::Player);
    ui.text_colored(cf(C_DIM), "PLAYERS IN GAME");

    if snap.players.is_empty() {
        ui.text_colored(cf(C_DIM), "No player detected.");
        return;
    }

    if let Some(_table) = ui.begin_table_with_flags(
        "##player_table",
        5,
        TableFlags::ROW_BG | TableFlags::BORDERS_INNER_H,
    ) {
        ui.table_setup_column("Color");
        ui.table_setup_column("Name");
        ui.table_setup_column("Role");
        ui.table_setup_column("Team");
        ui.table_setup_column("Status");
        ui.table_headers_row();

        for (i, p) in snap.players.iter().enumerate() {
            ui.table_next_row();

            ui.table_next_column();
            ui.color_button_config(format!("##pdot{i}"), p.color)
                .size([18.0, 18.0])
                .build();

            ui.table_next_column();
            if prefs.color_names {
                ui.text_colored(p.color, &p.name);
            } else {
                ui.text(&p.name);
            }
            if p.is_local {
                ui.same_line();
                ui.text_colored(cf(C_DIM), "(you)");
            }

            ui.table_next_column();
            if prefs.reveal_roles {
                ui.text_colored(
                    cf(if p.is_impostor { C_RED } else { C_GREEN }),
                    &p.role_label,
                );
            } else {
                ui.text_colored(cf(C_DIM), "???");
            }

            ui.table_next_column();
            if prefs.reveal_roles {
                if p.is_impostor {
                    ui.text_colored(cf(C_RED), "IMPOSTOR");
                } else {
                    ui.text_colored(cf(C_GREEN), "Crewmate");
                }
            } else {
                ui.text_colored(cf(C_DIM), "?");
            }

            ui.table_next_column();
            if p.is_dead {
                ui.text_colored(cf(C_DIM), "dead");
            } else {
                ui.text_colored(cf(C_GREEN), "alive");
            }
        }
    }
}

fn role_tab(ui: &Ui, snap: &Snapshot) {
    ui.dummy([0.0, 2.0]);
    ui.text_colored(cf(C_RED), "ROLE");

    let mut players: Vec<&PlayerRow> = snap.players.iter().collect();
    players.sort_by(|a, b| {
        b.is_impostor
            .cmp(&a.is_impostor)
            .then_with(|| a.name.cmp(&b.name))
    });

    let imps = players.iter().filter(|p| p.is_impostor).count();
    let alive = players.iter().filter(|p| !p.is_dead).count();
    ui.text_colored(cf(C_RED), format!("Impostors : {imps}"));
    ui.same_line();
    ui.text_colored(
        cf(C_GREEN),
        format!("Crewmates : {}", players.len().saturating_sub(imps)),
    );
    ui.same_line();
    ui.text_colored(cf(C_DIM), format!("Alive : {alive} / {}", players.len()));
    ui.separator();

    if players.is_empty() {
        ui.text_colored(cf(C_DIM), "No player detected.");
        return;
    }

    if let Some(_table) = ui.begin_table_with_flags(
        "##role_table",
        6,
        TableFlags::ROW_BG | TableFlags::BORDERS_INNER_H,
    ) {
        ui.table_setup_column("Color");
        ui.table_setup_column("Name");
        ui.table_setup_column("Color name");
        ui.table_setup_column("Role");
        ui.table_setup_column("Team");
        ui.table_setup_column("Status");
        ui.table_headers_row();

        for (i, p) in players.iter().enumerate() {
            ui.table_next_row();

            ui.table_next_column();
            ui.color_button_config(format!("##rdot{i}"), p.color)
                .size([18.0, 18.0])
                .build();

            ui.table_next_column();
            ui.text_colored(p.color, &p.name);
            if p.is_local {
                ui.same_line();
                ui.text_colored(cf(C_DIM), "(you)");
            }

            ui.table_next_column();
            ui.text_colored(p.color, color_name(p.color));

            ui.table_next_column();
            ui.text_colored(
                cf(if p.is_impostor { C_RED } else { C_GREEN }),
                &p.role_label,
            );

            ui.table_next_column();
            if p.is_impostor {
                ui.text_colored(cf(C_RED), "IMPOSTOR");
            } else {
                ui.text_colored(cf(C_GREEN), "Crewmate");
            }

            ui.table_next_column();
            if p.is_dead {
                ui.text_colored(cf(C_DIM), "dead");
            } else {
                ui.text_colored(cf(C_GREEN), "alive");
            }
        }
    }
}

fn visual_tab(ui: &Ui, prefs: &mut Prefs, snap: &Snapshot) {
    ui.dummy([0.0, 2.0]);
    ui.text_colored(cf(C_RED), "VISUAL");
    modules_section(ui, prefs, Category::Esp);
    ui.separator();

    if !prefs.module_on("minimap") {
        ui.text_colored(cf(C_DIM), "Minimap module is disabled.");
        return;
    }

    let Some(local) = snap.players.iter().find(|p| p.is_local) else {
        ui.text_colored(cf(C_DIM), "Local player not found - join a game.");
        return;
    };
    let origin = local.pos;

    ui.set_next_item_width(260.0);
    ui.slider("Radar range", 100.0, 1200.0, &mut prefs.radar_range);

    // --- radar -------------------------------------------------------------
    let size = 240.0f32;
    let pos = ui.cursor_screen_pos();
    ui.dummy([size, size]);
    let dl = ui.get_window_draw_list();
    let p1 = pos;
    let p2 = [pos[0] + size, pos[1] + size];
    let center = [pos[0] + size * 0.5, pos[1] + size * 0.5];

    dl.add_rect(p1, p2, col([10, 12, 20, 255]))
        .filled(true)
        .rounding(8.0)
        .build();
    dl.add_rect(p1, p2, col([68, 84, 130, 255]))
        .rounding(8.0)
        .thickness(1.5)
        .build();
    dl.add_line(
        [center[0] - 6.0, center[1]],
        [center[0] + 6.0, center[1]],
        col(C_DIM),
    )
    .build();
    dl.add_line(
        [center[0], center[1] - 6.0],
        [center[0], center[1] + 6.0],
        col(C_DIM),
    )
    .build();
    dl.add_circle(center, 3.5, col(C_YELLOW)).filled(true).build();

    let range = prefs.radar_range.max(1.0);
    let k = (size * 0.5 - 14.0) / range;
    let max_px = size * 0.5 - 14.0;

    for p in snap.players.iter().filter(|p| !p.is_local) {
        if !prefs.show_dead && p.is_dead {
            continue;
        }
        if prefs.only_impostors && !p.is_impostor {
            continue;
        }
        let d = [p.pos[0] - origin[0], p.pos[1] - origin[1]];
        let mut sp = [center[0] + d[0] * k, center[1] - d[1] * k];
        let dx = sp[0] - center[0];
        let dy = sp[1] - center[1];
        let dpx = (dx * dx + dy * dy).sqrt();
        if dpx > max_px {
            sp = [
                center[0] + dx / dpx * max_px,
                center[1] + dy / dpx * max_px,
            ];
        }
        dl.add_circle(sp, 5.0, colf(p.color)).filled(true).build();
        if p.is_impostor {
            dl.add_circle(sp, 8.0, col(C_RED)).thickness(1.5).build();
        }
        if prefs.color_names {
            dl.add_text([sp[0] + 8.0, sp[1] - 6.0], col(C_TEXT), &p.name);
        }
    }

    ui.separator();
    ui.text_colored(cf(C_DIM), "DISTANCES");

    let mut others: Vec<&PlayerRow> = snap.players.iter().filter(|p| !p.is_local).collect();
    others.sort_by(|a, b| {
        dist2(a.pos, origin)
            .partial_cmp(&dist2(b.pos, origin))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for p in others {
        if !prefs.show_dead && p.is_dead {
            continue;
        }
        if prefs.only_impostors && !p.is_impostor {
            continue;
        }
        let color = if prefs.reveal_roles && p.is_impostor {
            C_RED
        } else if p.is_dead {
            C_DIM
        } else {
            C_GREEN
        };
        let suffix = if prefs.reveal_roles {
            format!(" - {}", p.role_label)
        } else {
            String::new()
        };
        ui.text_colored(
            cf(color),
            format!("{:<10} {:>5.0} u{}", p.name, dist2(p.pos, origin), suffix),
        );
    }
}

fn world_tab(ui: &Ui, prefs: &mut Prefs, snap: &Snapshot) {
    ui.dummy([0.0, 2.0]);
    ui.text_colored(cf(C_RED), "WORLD");
    ui.text(format!("Attached : {}", snap.attached));
    ui.text(format!("GameAssembly : 0x{:X}", snap.module_base));
    ui.separator();

    let alive = snap.players.iter().filter(|p| !p.is_dead).count();
    let dead = snap.players.len() - alive;
    let imp_alive = snap
        .players
        .iter()
        .filter(|p| p.is_impostor && !p.is_dead)
        .count();
    let crew_alive = alive.saturating_sub(imp_alive);

    ui.text(format!("Alive : {alive}    Dead : {dead}"));
    ui.text_colored(cf(C_RED), format!("Impostors alive : {imp_alive}"));
    ui.text_colored(cf(C_GREEN), format!("Crewmates alive : {crew_alive}"));
    ui.separator();
    ui.text_colored(cf(C_YELLOW), "Session");
    ui.text_colored(
        cf(C_DIM),
        "Map, sabotage and task state will be read from ShipStatus next.",
    );
    ui.separator();
    modules_section(ui, prefs, Category::World);

    if prefs.module_on("max_fov") {
        ui.set_next_item_width(260.0);
        ui.slider("FOV size", 6.0, 30.0, &mut prefs.fov_size);
        ui.text_colored(
            cf(C_DIM),
            "Higher = more of the map visible (camera orthographic size).",
        );
    }
}

fn other_tab(ui: &Ui, prefs: &mut Prefs, snap: &Snapshot) {
    ui.dummy([0.0, 2.0]);
    ui.text_colored(cf(C_RED), "OTHER");
    ui.text("Menu key : LEFT SHIFT (toggle)");
    ui.text("Injected into Among Us - internal D3D11 menu");
    ui.separator();
    ui.checkbox("Show journal", &mut prefs.show_log);
    ui.separator();
    ui.text_colored(cf(C_DIM), "zvelt amongus - Rust IL2CPP tool");
    ui.text_colored(
        cf(C_DIM),
        "Read-only role reveal. No game files are modified.",
    );
    ui.separator();
    modules_section(ui, prefs, Category::Other);

    if prefs.show_log {
        ui.separator();
        ui.text_colored(cf(C_DIM), "JOURNAL");
        ui.child_window("##journal")
            .size([0.0, 150.0])
            .flags(WindowFlags::ALWAYS_VERTICAL_SCROLLBAR)
            .build(|| {
                if snap.logs.is_empty() {
                    ui.text_colored(cf(C_DIM), "(empty)");
                }
                for line in snap.logs.iter().rev().take(50) {
                    ui.text_colored(cf(C_DIM), line);
                }
            });
    }
}

// ---------------------------------------------------------------------------
// Style & petits dessins
// ---------------------------------------------------------------------------

pub fn apply_style(ctx: &mut Context) {
    let style = ctx.style_mut();
    style.window_rounding = 8.0;
    style.frame_rounding = 5.0;
    style.grab_rounding = 4.0;
    style.window_padding = [12.0, 10.0];
    style.item_spacing = [8.0, 6.0];
    style.frame_padding = [6.0, 4.0];

    style.colors[StyleColor::WindowBg as usize] = [0.045, 0.055, 0.10, 1.0];
    style.colors[StyleColor::ChildBg as usize] = [0.06, 0.07, 0.12, 1.0];
    style.colors[StyleColor::PopupBg as usize] = [0.06, 0.07, 0.12, 1.0];
    style.colors[StyleColor::Border as usize] = [0.20, 0.25, 0.40, 1.0];
    style.colors[StyleColor::FrameBg as usize] = [0.10, 0.12, 0.20, 1.0];
    style.colors[StyleColor::FrameBgHovered as usize] = [0.15, 0.18, 0.30, 1.0];
    style.colors[StyleColor::FrameBgActive as usize] = [0.18, 0.22, 0.36, 1.0];
    style.colors[StyleColor::TitleBg as usize] = [0.07, 0.08, 0.14, 1.0];
    style.colors[StyleColor::TitleBgActive as usize] = [0.12, 0.14, 0.24, 1.0];
    style.colors[StyleColor::Button as usize] = [0.14, 0.17, 0.28, 1.0];
    style.colors[StyleColor::ButtonHovered as usize] = [0.20, 0.25, 0.40, 1.0];
    style.colors[StyleColor::ButtonActive as usize] = [0.26, 0.32, 0.50, 1.0];
    style.colors[StyleColor::Header as usize] = [0.18, 0.22, 0.36, 1.0];
    style.colors[StyleColor::HeaderHovered as usize] = [0.24, 0.30, 0.48, 1.0];
    style.colors[StyleColor::HeaderActive as usize] = [0.30, 0.38, 0.60, 1.0];
    style.colors[StyleColor::Text as usize] = [0.90, 0.93, 1.0, 1.0];
    style.colors[StyleColor::TextDisabled as usize] = [0.45, 0.48, 0.58, 1.0];
    style.colors[StyleColor::Separator as usize] = [0.25, 0.30, 0.45, 1.0];
}

fn draw_bean(dl: &DrawListMut, p: [f32; 2], s: f32, color: [u8; 4]) {
    let c = ImColor32::from_rgba(color[0], color[1], color[2], color[3]);
    // backpack
    dl.add_rect(
        [p[0] - s * 1.1, p[1] - s * 0.2],
        [p[0] - s * 0.6, p[1] + s * 0.55],
        c,
    )
    .filled(true)
    .rounding(s * 0.2)
    .build();
    // body
    dl.add_rect([p[0] - s * 0.7, p[1] - s], [p[0] + s * 0.7, p[1] + s * 0.9], c)
        .filled(true)
        .rounding(s * 0.4)
        .build();
    // visor
    dl.add_rect(
        [p[0] - s * 0.05, p[1] - s * 0.75],
        [p[0] + s * 0.55, p[1] - s * 0.25],
        ImColor32::from_rgb(180, 220, 255),
    )
    .filled(true)
    .rounding(s * 0.15)
    .build();
    // legs
    dl.add_rect(
        [p[0] - s * 0.55, p[1] + s * 0.5],
        [p[0] - s * 0.15, p[1] + s * 1.05],
        c,
    )
    .filled(true)
    .rounding(s * 0.15)
    .build();
    dl.add_rect(
        [p[0] + s * 0.1, p[1] + s * 0.5],
        [p[0] + s * 0.5, p[1] + s * 1.05],
        c,
    )
    .filled(true)
    .rounding(s * 0.15)
    .build();
}
