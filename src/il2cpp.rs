//! Accès en lecture seule au runtime IL2CPP d'Among Us.
//!
//! La DLL est injectée dans le processus du jeu : on résout l'API exportée par
//! `GameAssembly.dll`, puis on lit les objets managés (liste des joueurs, rôle,
//! nom, couleur) sans jamais écrire dans le jeu.

#![allow(non_snake_case, dead_code)]

use crate::state::{is_impostor_role, role_label, PlayerRow};
use crate::win;
use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;

pub type Il2CppDomain = *mut c_void;
pub type Il2CppAssembly = *mut c_void;
pub type Il2CppImage = *mut c_void;
pub type Il2CppClass = *mut c_void;
pub type FieldInfo = *mut c_void;
pub type MethodInfo = *mut c_void;
pub type Il2CppObject = *mut c_void;
pub type Il2CppString = *mut c_void;

// Layouts du runtime (stables pour IL2CPP / .NET) :
//   Il2CppObject : klass(0x0), monitor(0x8)
//   Il2CppArray  : objet, bounds(0x10), max_length(0x18), données(0x20)
//   List<T>      : objet, _items(0x10), _size(0x18)
//   String       : objet, length(0x10), chars UTF-16(0x14)
const LIST_ITEMS: usize = 0x10;
const LIST_SIZE: usize = 0x18;
const ARRAY_LENGTH: usize = 0x18;
const ARRAY_DATA: usize = 0x20;
const STRING_LENGTH: usize = 0x10;
const STRING_CHARS: usize = 0x14;

macro_rules! il2cpp_api {
    ($( $field:ident => $name:literal : $ty:ty, )*) => {
        pub struct Il2CppApi {
            $( pub $field: $ty, )*
        }

        impl Il2CppApi {
            pub unsafe fn load(module: win::Hmodule) -> Option<Self> {
                Some(Self {
                    $( $field: {
                        let p = win::proc_address(module, $name)?;
                        std::mem::transmute::<*mut c_void, $ty>(p)
                    }, )*
                })
            }
        }
    };
}

il2cpp_api! {
    domain_get => "il2cpp_domain_get": unsafe extern "C" fn() -> Il2CppDomain,
    domain_get_assemblies => "il2cpp_domain_get_assemblies": unsafe extern "C" fn(Il2CppDomain, *mut usize) -> *const Il2CppAssembly,
    assembly_get_image => "il2cpp_assembly_get_image": unsafe extern "C" fn(Il2CppAssembly) -> Il2CppImage,
    image_get_name => "il2cpp_image_get_name": unsafe extern "C" fn(Il2CppImage) -> *const c_char,
    image_get_class_count => "il2cpp_image_get_class_count": unsafe extern "C" fn(Il2CppImage) -> usize,
    image_get_class => "il2cpp_image_get_class": unsafe extern "C" fn(Il2CppImage, usize) -> Il2CppClass,
    class_get_name => "il2cpp_class_get_name": unsafe extern "C" fn(Il2CppClass) -> *const c_char,
    class_get_namespace => "il2cpp_class_get_namespace": unsafe extern "C" fn(Il2CppClass) -> *const c_char,
    class_get_field_from_name => "il2cpp_class_get_field_from_name": unsafe extern "C" fn(Il2CppClass, *const c_char) -> FieldInfo,
    class_get_parent => "il2cpp_class_get_parent": unsafe extern "C" fn(Il2CppClass) -> Il2CppClass,
    field_get_offset => "il2cpp_field_get_offset": unsafe extern "C" fn(FieldInfo) -> usize,
    field_static_get_value => "il2cpp_field_static_get_value": unsafe extern "C" fn(FieldInfo, *mut c_void),
    class_get_method_from_name => "il2cpp_class_get_method_from_name": unsafe extern "C" fn(Il2CppClass, *const c_char, i32) -> MethodInfo,
    runtime_invoke => "il2cpp_runtime_invoke": unsafe extern "C" fn(MethodInfo, Il2CppObject, *mut *mut c_void, *mut *mut c_void) -> Il2CppObject,
    thread_attach => "il2cpp_thread_attach": unsafe extern "C" fn(Il2CppDomain) -> *mut c_void,
    object_unbox => "il2cpp_object_unbox": unsafe extern "C" fn(Il2CppObject) -> *mut c_void,
    string_length => "il2cpp_string_length": unsafe extern "C" fn(Il2CppString) -> i32,
    string_chars => "il2cpp_string_chars": unsafe extern "C" fn(Il2CppString) -> *const u16,
}

#[inline]
unsafe fn read_u8(base: *mut c_void, off: usize) -> u8 {
    ((base as *const u8).add(off) as *const u8).read_unaligned()
}

#[inline]
unsafe fn read_u16(base: *mut c_void, off: usize) -> u16 {
    ((base as *const u8).add(off) as *const u16).read_unaligned()
}

#[inline]
unsafe fn read_i32(base: *mut c_void, off: usize) -> i32 {
    ((base as *const u8).add(off) as *const i32).read_unaligned()
}

#[inline]
unsafe fn read_f32(base: *mut c_void, off: usize) -> f32 {
    ((base as *const u8).add(off) as *const f32).read_unaligned()
}

#[inline]
unsafe fn read_ptr(base: *mut c_void, off: usize) -> *mut c_void {
    ((base as *const u8).add(off) as *const *mut c_void).read_unaligned()
}
fn cname(name: &str) -> Option<CString> {
    CString::new(name).ok()
}

/// Nombre de lectures entre deux rafraîchissements des noms/couleurs.
const NAME_REFRESH_TICKS: u32 = 30;

struct CachedName {
    ptr: usize,
    name: String,
    color: [f32; 4],
    refreshed: u32,
}

/// Cache des noms/couleurs de joueurs entre deux lectures IL2CPP.
pub struct PlayerCache {
    entries: Vec<CachedName>,
    tick: u32,
}

impl PlayerCache {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            tick: 0,
        }
    }
}

pub struct AmongUs {
    api: Il2CppApi,
    pub module_base: usize,
    domain: Il2CppDomain,

    player_class: Il2CppClass,
    data_class: Il2CppClass,
    role_class: Option<Il2CppClass>,

    f_all_players: FieldInfo,
    f_local_player: Option<FieldInfo>,

    off_cached_data: usize,
    off_role_type: usize,
    off_role: usize,
    off_is_dead: usize,
    off_team_type: usize,
    off_role_in_behaviour: usize,
    off_net_transform: usize,
    off_last_position: usize,

    m_get_data: Option<MethodInfo>,
    m_get_name: Option<MethodInfo>,
    m_get_color: Option<MethodInfo>,
}

impl AmongUs {
    /// Résout le runtime IL2CPP et les classes d'Among Us.
    ///
    /// À appeler depuis un thread qui restera vivant : le thread est attaché au
    /// runtime IL2CPP.
    pub unsafe fn attach() -> Result<Self, String> {
        let module = win::module_base("GameAssembly.dll")
            .ok_or_else(|| "GameAssembly.dll not found in process".to_string())?;
        let api = Il2CppApi::load(module)
            .ok_or_else(|| "exported IL2CPP API is incomplete".to_string())?;

        let domain = (api.domain_get)();
        if domain.is_null() {
            return Err("IL2CPP domain is not initialized yet".into());
        }

        // L'image Assembly-CSharp contient PlayerControl.
        let mut count = 0usize;
        let assemblies = (api.domain_get_assemblies)(domain, &mut count);
        if assemblies.is_null() || count == 0 {
            return Err("no IL2CPP assembly loaded".into());
        }

        let mut image: Il2CppImage = ptr::null_mut();
        for i in 0..count {
            let asm = *assemblies.add(i);
            let img = (api.assembly_get_image)(asm);
            if img.is_null() {
                continue;
            }
            if find_class(&api, img, "PlayerControl").is_some() {
                image = img;
                break;
            }
        }
        if image.is_null() {
            return Err("PlayerControl class not found (game not in a match yet?)".into());
        }

        let player_class = find_class(&api, image, "PlayerControl")
            .ok_or_else(|| "PlayerControl not found".to_string())?;
        let data_class = find_class(&api, image, "NetworkedPlayerInfo")
            .ok_or_else(|| "NetworkedPlayerInfo not found".to_string())?;
        let role_class = find_class(&api, image, "RoleBehaviour");
        let net_transform_class = find_class(&api, image, "CustomNetworkTransform");

        // Attache ce thread au runtime : nécessaire pour les appels managés.
        (api.thread_attach)(domain);

        let f_all_players = field(&api, player_class, "AllPlayerControls")
            .ok_or_else(|| "PlayerControl.AllPlayerControls field not found".to_string())?;
        let f_local_player = field(&api, player_class, "LocalPlayer");

        let off_cached_data = offset(&api, player_class, "CachedPlayerData")
            .ok_or_else(|| "PlayerControl.CachedPlayerData field not found".to_string())?;

        let off_role_type = offset(&api, data_class, "RoleType")
            .ok_or_else(|| "NetworkedPlayerInfo.RoleType field not found".to_string())?;
        let off_role = offset(&api, data_class, "Role").unwrap_or(0);
        let off_is_dead = offset(&api, data_class, "IsDead")
            .ok_or_else(|| "NetworkedPlayerInfo.IsDead field not found".to_string())?;

        let (off_team_type, off_role_in_behaviour) = match role_class {
            Some(rc) => (
                offset(&api, rc, "TeamType").unwrap_or(usize::MAX),
                offset(&api, rc, "Role").unwrap_or(usize::MAX),
            ),
            None => (usize::MAX, usize::MAX),
        };

        let off_net_transform = offset(&api, player_class, "NetTransform").unwrap_or(0);
        let off_last_position = match net_transform_class {
            Some(nt) => offset(&api, nt, "lastPosition").unwrap_or(0),
            None => 0,
        };

        let m_get_data = method(&api, player_class, "get_Data", 0);
        let m_get_name = method(&api, data_class, "get_PlayerName", 0);
        let m_get_color = method(&api, data_class, "get_Color", 0);

        // Vérifie la convention RVA du dump sur une méthode connue.
        if let Some(m) = m_get_data {
            let pointer = *(m as *const usize);
            let rva = pointer.wrapping_sub(module as usize);
            tracing::info!("get_Data methodPointer RVA = 0x{rva:X} (expected 0x6C0050)");
        }

        // API caméra (UnityEngine.CoreModule) utilisée par le module max_fov
        // et par l'ESP (position réelle de la caméra).
        let mut camera_api = false;
        if let Some(camera_class) = find_class_anywhere(&api, "UnityEngine", "Camera") {
            let get_main = method(&api, camera_class, "get_main", 0);
            let set_ortho = method(&api, camera_class, "set_orthographicSize", 1);
            let component_class = find_class_anywhere(&api, "UnityEngine", "Component");
            let transform_class = find_class_anywhere(&api, "UnityEngine", "Transform");
            let get_transform =
                component_class.and_then(|c| method(&api, c, "get_transform", 0));
            let get_position =
                transform_class.and_then(|t| method(&api, t, "get_position", 0));

            if let (Some(get_main), Some(set_ortho), Some(get_transform), Some(get_position)) =
                (get_main, set_ortho, get_transform, get_position)
            {
                crate::module::max_fov::provide_api(
                    api.runtime_invoke as *mut c_void,
                    get_main,
                    set_ortho,
                    get_transform,
                    get_position,
                    api.object_unbox as *mut c_void,
                );
                camera_api = true;
            }
        }
        tracing::info!("Camera API resolved: {camera_api}");

        // API ShadowQuad (HudManager) pour retirer complètement l'ombre.
        let mut shadow_api = false;
        let hud_class = find_class(&api, image, "HudManager");
        tracing::info!("shadow: HudManager={}", hud_class.is_some());
        if let Some(hud_class) = hud_class {
            let shadow_quad = field(&api, hud_class, "ShadowQuad");
            tracing::info!("shadow: ShadowQuad={}", shadow_quad.is_some());
            if let Some(shadow_quad) = shadow_quad {
                let quad_offset = (api.field_get_offset)(shadow_quad);
                let instance_field = find_field_in_hierarchy(&api, hud_class, "_instance");
                tracing::info!("shadow: Instance={}", instance_field.is_some());
                let component_class = find_class_anywhere(&api, "UnityEngine", "Component");
                let gameobject_class = find_class_anywhere(&api, "UnityEngine", "GameObject");
                tracing::info!(
                    "shadow: Component={}, GameObject={}",
                    component_class.is_some(),
                    gameobject_class.is_some()
                );
                if let (Some(instance), Some(component), Some(gameobject)) =
                    (instance_field, component_class, gameobject_class)
                {
                    let get_gameobject = method(&api, component, "get_gameObject", 0);
                    let set_active = method(&api, gameobject, "SetActive", 1);
                    tracing::info!(
                        "shadow: get_gameObject={}, SetActive={}",
                        get_gameobject.is_some(),
                        set_active.is_some()
                    );
                    if let (Some(get_gameobject), Some(set_active)) =
                        (get_gameobject, set_active)
                    {
                        crate::module::full_bright::provide_shadow_api(
                            api.runtime_invoke as *mut c_void,
                            api.field_static_get_value as *mut c_void,
                            instance,
                            quad_offset,
                            get_gameobject,
                            set_active,
                        );
                        shadow_api = true;
                    }
                }
            }
        }
        tracing::info!("Shadow API resolved: {shadow_api}");

        // API choose_role : forcer le rôle local à l'attribution.
        let mut choose_role_api = false;
        if let Some(f_local) = f_local_player {
            crate::module::choose_role::provide_api(
                f_local,
                api.field_static_get_value as *mut c_void,
            );
            choose_role_api = true;
        }
        tracing::info!("Choose role API resolved: {choose_role_api}");

        // API anti_vote : réécriture des votes contre le joueur local.
        let mut anti_vote_api = false;
        if let Some(f_local) = f_local_player {
            let player_id = offset(&api, player_class, "PlayerId");
            let meeting = find_class(&api, image, "MeetingHud");
            let vote_area = find_class(&api, image, "PlayerVoteArea");
            tracing::info!(
                "anti_vote: player_id={:?} MeetingHud={} PlayerVoteArea={}",
                player_id,
                meeting.is_some(),
                vote_area.is_some()
            );
            if let (Some(player_id), Some(meeting), Some(vote_area)) =
                (player_id, meeting, vote_area)
            {
                let states = offset(&api, meeting, "playerStates");
                // Le nom IL2CPP réel d'un backing field garde les chevrons.
                let voted_for = offset(&api, vote_area, "<VotedForId>k__BackingField")
                    .or_else(|| offset(&api, vote_area, "_VotedForId_k__BackingField"));
                tracing::info!(
                    "anti_vote: playerStates={:?} VotedForId={:?}",
                    states,
                    voted_for
                );
                if let (Some(states), Some(voted_for)) = (states, voted_for) {
                    crate::module::anti_vote::provide_api(
                        api.field_static_get_value as *mut c_void,
                        f_local,
                        player_id,
                        states,
                        voted_for,
                    );
                    anti_vote_api = true;
                }
            }
        }
        tracing::info!("Anti vote API resolved: {anti_vote_api}");

        Ok(Self {
            api,
            module_base: module as usize,
            domain,
            player_class,
            data_class,
            role_class,
            f_all_players,
            f_local_player,
            off_cached_data,
            off_role_type,
            off_role,
            off_is_dead,
            off_team_type,
            off_role_in_behaviour,
            off_net_transform,
            off_last_position,
            m_get_data,
            m_get_name,
            m_get_color,
        })
    }

    pub fn domain(&self) -> Il2CppDomain {
        self.domain
    }

    pub fn image_name(&self) -> String {
        format!(
            "PlayerControl @ {:?}, NetworkedPlayerInfo @ {:?}, RoleBehaviour {}",
            self.player_class, self.data_class, self.role_class.is_some()
        )
    }

    /// Décrit ce qui a été résolu, pour diagnostiquer une version du jeu.
    pub fn readiness(&self) -> String {
        format!(
            "data=0x{:X}, role=0x{:X}, role_type=0x{:X}, dead=0x{:X}, net=0x{:X}, pos=0x{:X}, team={}, name={}, color={}, role_behaviour={}",
            self.off_cached_data,
            self.off_role,
            self.off_role_type,
            self.off_is_dead,
            self.off_net_transform,
            self.off_last_position,
            if self.off_team_type != usize::MAX { "ok" } else { "absent" },
            if self.m_get_name.is_some() { "ok" } else { "absent" },
            if self.m_get_color.is_some() { "ok" } else { "absent" },
            if self.role_class.is_some() { "ok" } else { "absent" },
        )
    }

    /// Lit la liste des joueurs de la partie en cours.
    ///
    /// `cache` évite de rappeler `get_PlayerName`/`get_Color` (coûteux) à
    /// chaque frame : ils ne sont rafraîchis que toutes les
    /// [`NAME_REFRESH_TICKS`] lectures, tandis que positions/rôles/statut sont
    /// relus à chaque appel.
    pub unsafe fn players(&self, cache: &mut PlayerCache) -> Vec<PlayerRow> {
        let mut out = Vec::new();
        cache.tick = cache.tick.wrapping_add(1);

        let mut list: *mut c_void = ptr::null_mut();
        (self.api.field_static_get_value)(self.f_all_players, &mut list as *mut _ as *mut c_void);
        if list.is_null() {
            cache.entries.clear();
            return out;
        }

        let mut local: *mut c_void = ptr::null_mut();
        if let Some(f) = self.f_local_player {
            (self.api.field_static_get_value)(f, &mut local as *mut _ as *mut c_void);
        }

        let mut seen: Vec<usize> = Vec::new();

        for pc in self.list_items(list) {
            if pc.is_null() {
                continue;
            }

            let mut data = read_ptr(pc, self.off_cached_data);
            if data.is_null() {
                if let Some(m) = self.m_get_data {
                    data = self.invoke(m, pc);
                }
            }
            if data.is_null() {
                continue;
            }

            let role_type = read_u16(data, self.off_role_type);
            let is_dead = read_u8(data, self.off_is_dead) != 0;

            let mut role_for_label = role_type;
            let mut is_impostor = None;

            if self.off_role != 0 {
                let role_obj = read_ptr(data, self.off_role);
                if !role_obj.is_null() {
                    if self.off_team_type != usize::MAX {
                        is_impostor = Some(read_i32(role_obj, self.off_team_type) == 1);
                    }
                    if self.off_role_in_behaviour != usize::MAX {
                        role_for_label = read_u16(role_obj, self.off_role_in_behaviour);
                    }
                }
            }

            let is_impostor =
                is_impostor.unwrap_or_else(|| is_impostor_role(role_type));

            // Position monde via CustomNetworkTransform.lastPosition.
            let mut pos = [0.0f32; 2];
            if self.off_net_transform != 0 && self.off_last_position != 0 {
                let net = read_ptr(pc, self.off_net_transform);
                if !net.is_null() {
                    pos = [
                        read_f32(net, self.off_last_position),
                        read_f32(net, self.off_last_position + 4),
                    ];
                }
            }

            let key = pc as usize;
            seen.push(key);
            let cached = cache.entries.iter().position(|e| e.ptr == key);
            let fresh = cached
                .map(|i| cache.tick.wrapping_sub(cache.entries[i].refreshed) < NAME_REFRESH_TICKS)
                .unwrap_or(false);
            let (name, color) = if fresh {
                let entry = &cache.entries[cached.unwrap()];
                (entry.name.clone(), entry.color)
            } else {
                let name = self.player_name(data);
                let color = self.player_color(data);
                match cached {
                    Some(i) => {
                        cache.entries[i] = CachedName {
                            ptr: key,
                            name: name.clone(),
                            color,
                            refreshed: cache.tick,
                        }
                    }
                    None => cache.entries.push(CachedName {
                        ptr: key,
                        name: name.clone(),
                        color,
                        refreshed: cache.tick,
                    }),
                }
                (name, color)
            };

            out.push(PlayerRow {
                name,
                color,
                role_type: role_for_label,
                role_label: role_label(role_for_label).to_string(),
                is_impostor,
                is_dead,
                is_local: pc == local,
                pos,
            });
        }

        cache.entries.retain(|e| seen.contains(&e.ptr));
        out
    }

    unsafe fn list_items(&self, list: *mut c_void) -> Vec<*mut c_void> {
        let items = read_ptr(list, LIST_ITEMS);
        let size = read_i32(list, LIST_SIZE);
        if items.is_null() || size <= 0 {
            return Vec::new();
        }
        let max = read_i32(items, ARRAY_LENGTH).max(0);
        let n = (size as usize).min(max as usize).min(64);
        let data = (items as *const u8).add(ARRAY_DATA) as *const *mut c_void;
        (0..n).map(|i| *data.add(i)).collect()
    }

    unsafe fn invoke(&self, method: MethodInfo, obj: Il2CppObject) -> Il2CppObject {
        let mut exc: *mut c_void = ptr::null_mut();
        let result = (self.api.runtime_invoke)(method, obj, ptr::null_mut(), &mut exc);
        if !exc.is_null() {
            return ptr::null_mut();
        }
        result
    }

    unsafe fn player_name(&self, data: Il2CppObject) -> String {
        if let Some(m) = self.m_get_name {
            let s = self.invoke(m, data);
            if !s.is_null() {
                let len = (self.api.string_length)(s).max(0) as usize;
                let chars = (self.api.string_chars)(s);
                if !chars.is_null() {
                    return String::from_utf16_lossy(std::slice::from_raw_parts(chars, len));
                }
            }
        }
        "?".to_string()
    }

    unsafe fn player_color(&self, data: Il2CppObject) -> [f32; 4] {
        if let Some(m) = self.m_get_color {
            let boxed = self.invoke(m, data);
            if !boxed.is_null() {
                let p = (self.api.object_unbox)(boxed) as *const f32;
                if !p.is_null() {
                    return [*p, *p.add(1), *p.add(2), *p.add(3)];
                }
            }
        }
        [1.0, 1.0, 1.0, 1.0]
    }
}

unsafe fn find_class(api: &Il2CppApi, image: Il2CppImage, name: &str) -> Option<Il2CppClass> {
    let count = (api.image_get_class_count)(image);
    for i in 0..count {
        let klass = (api.image_get_class)(image, i);
        if klass.is_null() {
            continue;
        }
        let ptr = (api.class_get_name)(klass);
        if ptr.is_null() {
            continue;
        }
        if let Ok(class_name) = CStr::from_ptr(ptr).to_str() {
            if class_name == name {
                return Some(klass);
            }
        }
    }
    None
}

/// Cherche une classe par nom + namespace dans toutes les images chargées.
unsafe fn find_class_anywhere(
    api: &Il2CppApi,
    namespace: &str,
    name: &str,
) -> Option<Il2CppClass> {
    let domain = (api.domain_get)();
    if domain.is_null() {
        return None;
    }
    let mut count = 0usize;
    let assemblies = (api.domain_get_assemblies)(domain, &mut count);
    if assemblies.is_null() {
        return None;
    }
    for i in 0..count {
        let image = (api.assembly_get_image)(*assemblies.add(i));
        if image.is_null() {
            continue;
        }
        let class_count = (api.image_get_class_count)(image);
        for j in 0..class_count {
            let klass = (api.image_get_class)(image, j);
            if klass.is_null() {
                continue;
            }
            let name_ptr = (api.class_get_name)(klass);
            if name_ptr.is_null()
                || CStr::from_ptr(name_ptr).to_str().map(|s| s == name) != Ok(true)
            {
                continue;
            }
            let ns_ptr = (api.class_get_namespace)(klass);
            if ns_ptr.is_null() {
                continue;
            }
            if CStr::from_ptr(ns_ptr).to_str().map(|s| s == namespace) == Ok(true) {
                return Some(klass);
            }
        }
    }
    None
}

unsafe fn field(api: &Il2CppApi, class: Il2CppClass, name: &str) -> Option<FieldInfo> {
    let c = cname(name)?;
    let f = (api.class_get_field_from_name)(class, c.as_ptr());
    (!f.is_null()).then_some(f)
}

unsafe fn offset(api: &Il2CppApi, class: Il2CppClass, name: &str) -> Option<usize> {
    field(api, class, name).map(|f| (api.field_get_offset)(f))
}

/// Cherche un champ dans la classe puis dans ses classes parentes
/// (ex. `DestroyableSingleton<T>.Instance`).
unsafe fn find_field_in_hierarchy(
    api: &Il2CppApi,
    class: Il2CppClass,
    name: &str,
) -> Option<FieldInfo> {
    let mut current = class;
    for _ in 0..8 {
        if current.is_null() {
            return None;
        }
        if let Some(f) = field(api, current, name) {
            return Some(f);
        }
        current = (api.class_get_parent)(current);
    }
    None
}

unsafe fn method(
    api: &Il2CppApi,
    class: Il2CppClass,
    name: &str,
    argc: i32,
) -> Option<MethodInfo> {
    let c = cname(name)?;
    let m = (api.class_get_method_from_name)(class, c.as_ptr(), argc);
    (!m.is_null()).then_some(m)
}
