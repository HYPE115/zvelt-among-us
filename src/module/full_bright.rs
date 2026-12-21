//! Full bright : supprime les ombres d'Among Us en forçant le rayon de
//! lumière calculé par `ShipStatus.CalculateLightRadius` à une grande valeur.
//!
//! Les joueurs (et tout ce qui est masqué par le brouillard) deviennent
//! visibles même derrière un mur, dans la limite de la caméra.

use crate::detour::Detour;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};
use std::sync::OnceLock;

pub static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn set_enabled(value: bool) {
    ENABLED.store(value, Ordering::Relaxed);
}

/// Reçoit l'API IL2CPP nécessaire pour désactiver le ShadowQuad du HUD.
pub fn provide_shadow_api(
    invoke: *mut c_void,
    static_get: *mut c_void,
    hud_instance: *mut c_void,
    shadow_quad_offset: usize,
    get_gameobject: *mut c_void,
    set_active: *mut c_void,
) {
    INVOKE.store(invoke, Ordering::SeqCst);
    STATIC_GET.store(static_get, Ordering::SeqCst);
    HUD_INSTANCE_FIELD.store(hud_instance, Ordering::SeqCst);
    SHADOW_QUAD_OFFSET.store(shadow_quad_offset, Ordering::SeqCst);
    GET_GAMEOBJECT.store(get_gameobject, Ordering::SeqCst);
    SET_ACTIVE.store(set_active, Ordering::SeqCst);
}

/// Le joueur local est-il mort ? (fantôme : pas d'ombre)
pub fn set_local_dead(dead: bool) {
    LOCAL_DEAD.store(dead, Ordering::Relaxed);
}

/// Active/désactive le ShadowQuad selon full bright et max FOV.
///
/// Appelé à chaque frame depuis le hook de FollowerCamera.Update (thread
/// principal du jeu).
pub unsafe fn tick_shadows() {
    let invoke_ptr = INVOKE.load(Ordering::SeqCst);
    let static_get_ptr = STATIC_GET.load(Ordering::SeqCst);
    let hud_instance = HUD_INSTANCE_FIELD.load(Ordering::SeqCst);
    let quad_offset = SHADOW_QUAD_OFFSET.load(Ordering::SeqCst);
    let get_gameobject = GET_GAMEOBJECT.load(Ordering::SeqCst);
    let set_active = SET_ACTIVE.load(Ordering::SeqCst);

    if invoke_ptr.is_null()
        || static_get_ptr.is_null()
        || hud_instance.is_null()
        || quad_offset == 0
        || get_gameobject.is_null()
        || set_active.is_null()
    {
        return;
    }

    let invoke: InvokeFn = std::mem::transmute(invoke_ptr);
    let static_get: StaticGetFn = std::mem::transmute(static_get_ptr);

    let mut hud: *mut c_void = ptr::null_mut();
    static_get(hud_instance, &mut hud as *mut _ as *mut c_void);
    if hud.is_null() {
        return;
    }

    let quad = ((hud as *const u8).add(quad_offset) as *const *mut c_void).read_unaligned();
    if quad.is_null() {
        return;
    }

    let mut exc: *mut c_void = ptr::null_mut();
    let gameobject = invoke(get_gameobject, quad, ptr::null_mut(), &mut exc);
    if gameobject.is_null() || !exc.is_null() {
        return;
    }

    let desired = !(ENABLED.load(Ordering::Relaxed)
        || crate::module::max_fov::is_enabled())
        && !LOCAL_DEAD.load(Ordering::Relaxed);

    if !desired {
        // On force l'extinction à chaque frame : le jeu peut le réactiver.
        let mut active = false;
        let mut args = [&mut active as *mut bool as *mut c_void];
        let mut exc: *mut c_void = ptr::null_mut();
        invoke(set_active, gameobject, args.as_mut_ptr(), &mut exc);
        SHADOW_WAS_OFF.store(true, Ordering::Relaxed);
    } else if SHADOW_WAS_OFF.swap(false, Ordering::Relaxed) {
        let mut active = true;
        let mut args = [&mut active as *mut bool as *mut c_void];
        let mut exc: *mut c_void = ptr::null_mut();
        invoke(set_active, gameobject, args.as_mut_ptr(), &mut exc);
    }
}

type LightFn = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> f32;
type InvokeFn =
    unsafe extern "C" fn(*mut c_void, *mut c_void, *mut *mut c_void, *mut *mut c_void) -> *mut c_void;
type StaticGetFn = unsafe extern "C" fn(*mut c_void, *mut c_void);

static SHIP_HOOK: OnceLock<Detour<LightFn>> = OnceLock::new();
static AIRSHIP_HOOK: OnceLock<Detour<LightFn>> = OnceLock::new();

// API du ShadowQuad (HudManager) pour enlever complètement l'ombre.
static INVOKE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static STATIC_GET: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static HUD_INSTANCE_FIELD: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static SHADOW_QUAD_OFFSET: AtomicUsize = AtomicUsize::new(0);
static GET_GAMEOBJECT: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static SET_ACTIVE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static LOCAL_DEAD: AtomicBool = AtomicBool::new(false);
static SHADOW_WAS_OFF: AtomicBool = AtomicBool::new(false);

// RVA issus du dump IL2CPP (GameDump.hpp) de la version installée.
const SHIPSTATUS_CALCULATE_LIGHT_RADIUS: usize = 0x74C2B0;
const AIRSHIP_CALCULATE_LIGHT_RADIUS: usize = 0x5885F0;

/// Installe les deux hooks (ShipStatus de base + override d'Airship).
///
/// # Safety
/// `module_base` doit être la base chargée de GameAssembly.dll.
pub unsafe fn install(module_base: usize) -> Result<(), String> {
    let ship: LightFn =
        std::mem::transmute(module_base + SHIPSTATUS_CALCULATE_LIGHT_RADIUS);
    let airship: LightFn =
        std::mem::transmute(module_base + AIRSHIP_CALCULATE_LIGHT_RADIUS);

    // On tente les deux même si le premier échoue : un échec d'allocation peut
    // être résolu par le second (pool mémoire partagé), puis on retente.
    let ship_result = Detour::install(&SHIP_HOOK, ship, detour_ship);
    let airship_result = Detour::install(&AIRSHIP_HOOK, airship, detour_airship);
    ship_result?;
    airship_result?;
    Ok(())
}

unsafe extern "C" fn detour_ship(
    this: *mut c_void,
    player: *mut c_void,
    method: *mut c_void,
) -> f32 {
    if ENABLED.load(Ordering::Relaxed) {
        return 10.0;
    }
    match SHIP_HOOK.get() {
        Some(detour) => detour.call(this, player, method),
        None => 0.0,
    }
}

unsafe extern "C" fn detour_airship(
    this: *mut c_void,
    player: *mut c_void,
    method: *mut c_void,
) -> f32 {
    if ENABLED.load(Ordering::Relaxed) {
        return 10.0;
    }
    match AIRSHIP_HOOK.get() {
        Some(detour) => detour.call(this, player, method),
        None => 0.0,
    }
}
