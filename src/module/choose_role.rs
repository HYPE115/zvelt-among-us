//! Choose your role in the lobby : le rôle choisi est forcé au moment où
//! Among Us attribue le rôle au joueur local (`RoleManager.SetRole`).

use crate::detour::Detour;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicPtr, AtomicU16, Ordering};
use std::sync::OnceLock;

/// Rôle choisi (valeur `RoleTypes`), `0xFFFF` = aucun.
static CHOSEN: AtomicU16 = AtomicU16::new(0xFFFF);

static SET_ROLE: OnceLock<Detour<SetRoleFn>> = OnceLock::new();
static LOCAL_PLAYER_FIELD: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static STATIC_GET: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

// RVA de RoleManager.SetRole(PlayerControl, RoleTypes) (GameDump.hpp).
const ROLEMANAGER_SET_ROLE: usize = 0x70CFC0;

type StaticGetFn = unsafe extern "C" fn(*mut c_void, *mut c_void);
type SetRoleFn = unsafe extern "C" fn(*mut c_void, *mut c_void, u16, *mut c_void);

pub fn set_chosen(role: u16) {
    CHOSEN.store(role, Ordering::Relaxed);
}

pub fn clear() {
    CHOSEN.store(0xFFFF, Ordering::Relaxed);
}

pub fn chosen() -> Option<u16> {
    let value = CHOSEN.load(Ordering::Relaxed);
    if value == 0xFFFF {
        None
    } else {
        Some(value)
    }
}

/// Rôles impostor proposés dans le menu déroulant.
pub const IMPOSTOR_ROLES: &[(&str, u16)] = &[
    ("Impostor", 1),
    ("Shapeshifter", 5),
    ("Phantom", 9),
    ("Viper", 18),
];

/// Rôles crewmate proposés dans le menu déroulant.
pub const CREWMATE_ROLES: &[(&str, u16)] = &[
    ("Crewmate", 0),
    ("Scientist", 2),
    ("Engineer", 3),
    ("Guardian Angel", 4),
    ("Noisemaker", 8),
    ("Tracker", 10),
    ("Detective", 12),
    ("Judge", 19),
    ("Spirit Guide", 21),
];

pub fn provide_api(local_player_field: *mut c_void, static_get: *mut c_void) {
    LOCAL_PLAYER_FIELD.store(local_player_field, Ordering::SeqCst);
    STATIC_GET.store(static_get, Ordering::SeqCst);
}

/// # Safety
/// `module_base` doit être la base chargée de GameAssembly.dll.
pub unsafe fn install(module_base: usize) -> Result<(), String> {
    let target: SetRoleFn = std::mem::transmute(module_base + ROLEMANAGER_SET_ROLE);
    Detour::install(&SET_ROLE, target, set_role_detour)
}

unsafe extern "C" fn set_role_detour(
    this: *mut c_void,
    target: *mut c_void,
    role: u16,
    method: *mut c_void,
) {
    let mut role = role;

    // Ne pas toucher aux rôles de fantôme (après une mort / éjection).
    let is_ghost = matches!(role, 6 | 7);
    if !is_ghost {
        if let Some(chosen) = chosen() {
            let local_field = LOCAL_PLAYER_FIELD.load(Ordering::SeqCst);
            let static_get_ptr = STATIC_GET.load(Ordering::SeqCst);
            if !local_field.is_null() && !static_get_ptr.is_null() {
                let static_get: StaticGetFn = std::mem::transmute(static_get_ptr);
                let mut local: *mut c_void = ptr::null_mut();
                static_get(local_field, &mut local as *mut _ as *mut c_void);
                if !local.is_null() && target == local {
                    role = chosen;
                }
            }
        }
    }

    if let Some(detour) = SET_ROLE.get() {
        detour.call(this, target, role, method);
    }
}
