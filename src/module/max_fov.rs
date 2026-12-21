//! Max FOV : agrandit la caméra du jeu pour voir toute la carte.
//!
//! Le hook sur `FollowerCamera.Update` remet l'`orthographicSize` de
//! `Camera.main` à la valeur choisie après la mise à jour du jeu, sinon
//! Among Us la réinitialise à chaque frame. Il publie aussi la taille ortho et
//! la position réelle de la caméra pour l'ESP.

use minhook::MinHook;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};

pub static ENABLED: AtomicBool = AtomicBool::new(false);

static SIZE_BITS: AtomicU32 = AtomicU32::new((12.0f32).to_bits());
static CURRENT_ORTHO_BITS: AtomicU32 = AtomicU32::new((3.0f32).to_bits());
static CAMERA_X_BITS: AtomicU32 = AtomicU32::new(0);
static CAMERA_Y_BITS: AtomicU32 = AtomicU32::new(0);

static ORIGINAL_UPDATE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

// API IL2CPP fournie par `il2cpp::AmongUs::attach`.
static INVOKE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static GET_MAIN_CAMERA: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static SET_ORTHO_SIZE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static GET_TRANSFORM: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static GET_POSITION: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static OBJECT_UNBOX: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

// RVA de FollowerCamera.Update (GameDump.hpp).
const FOLLOWER_CAMERA_UPDATE: usize = 0x90DD50;

type InvokeFn = unsafe extern "C" fn(
    *mut c_void,
    *mut c_void,
    *mut *mut c_void,
    *mut *mut c_void,
) -> *mut c_void;
type UpdateFn = unsafe extern "system" fn(*mut c_void, *mut c_void);
type UnboxFn = unsafe extern "C" fn(*mut c_void) -> *mut c_void;

pub fn set_enabled(value: bool) {
    ENABLED.store(value, Ordering::Relaxed);
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn set_size(value: f32) {
    SIZE_BITS.store(value.to_bits(), Ordering::Relaxed);
}

/// Taille orthographique actuellement appliquée à la caméra (lue par l'ESP).
pub fn current_ortho() -> f32 {
    f32::from_bits(CURRENT_ORTHO_BITS.load(Ordering::Relaxed))
}

/// Position monde de `Camera.main` (publiée à chaque frame).
pub fn camera_pos() -> [f32; 2] {
    [
        f32::from_bits(CAMERA_X_BITS.load(Ordering::Relaxed)),
        f32::from_bits(CAMERA_Y_BITS.load(Ordering::Relaxed)),
    ]
}

/// Reçoit les pointeurs vers les méthodes managées résolues par `il2cpp`.
#[allow(clippy::too_many_arguments)]
pub fn provide_api(
    invoke: *mut c_void,
    get_main_camera: *mut c_void,
    set_ortho_size: *mut c_void,
    get_transform: *mut c_void,
    get_position: *mut c_void,
    object_unbox: *mut c_void,
) {
    INVOKE.store(invoke, Ordering::SeqCst);
    GET_MAIN_CAMERA.store(get_main_camera, Ordering::SeqCst);
    SET_ORTHO_SIZE.store(set_ortho_size, Ordering::SeqCst);
    GET_TRANSFORM.store(get_transform, Ordering::SeqCst);
    GET_POSITION.store(get_position, Ordering::SeqCst);
    OBJECT_UNBOX.store(object_unbox, Ordering::SeqCst);
}

/// # Safety
/// `module_base` doit être la base chargée de GameAssembly.dll.
pub unsafe fn install(module_base: usize) -> Result<(), String> {
    let target = module_base + FOLLOWER_CAMERA_UPDATE;
    let original = MinHook::create_hook(target as *mut c_void, update_detour as *mut c_void)
        .map_err(|e| format!("MinHook create_hook 0x{target:X}: {e}"))?;
    ORIGINAL_UPDATE.store(original, Ordering::SeqCst);
    MinHook::enable_hook(target as *mut c_void)
        .map_err(|e| format!("MinHook enable_hook 0x{target:X}: {e}"))?;
    Ok(())
}

unsafe extern "system" fn update_detour(this: *mut c_void, method: *mut c_void) {
    let original: UpdateFn = std::mem::transmute(ORIGINAL_UPDATE.load(Ordering::SeqCst));
    original(this, method);

    crate::module::full_bright::tick_shadows();

    let invoke_ptr = INVOKE.load(Ordering::SeqCst);
    let get_main = GET_MAIN_CAMERA.load(Ordering::SeqCst);
    let set_ortho = SET_ORTHO_SIZE.load(Ordering::SeqCst);
    if invoke_ptr.is_null() || get_main.is_null() || set_ortho.is_null() {
        return;
    }

    let invoke: InvokeFn = std::mem::transmute(invoke_ptr);

    let mut exc: *mut c_void = ptr::null_mut();
    let camera = invoke(get_main, ptr::null_mut(), ptr::null_mut(), &mut exc);
    if camera.is_null() || !exc.is_null() {
        return;
    }

    // Désactivé : on remet la taille par défaut (3.0), sinon Among Us garde
    // la dernière valeur qu'on a écrite.
    let mut size = if ENABLED.load(Ordering::Relaxed) {
        f32::from_bits(SIZE_BITS.load(Ordering::Relaxed))
    } else {
        3.0
    };
    CURRENT_ORTHO_BITS.store(size.to_bits(), Ordering::Relaxed);
    let mut args = [&mut size as *mut f32 as *mut c_void];
    let mut exc: *mut c_void = ptr::null_mut();
    invoke(set_ortho, camera, args.as_mut_ptr(), &mut exc);

    // Position réelle de la caméra (via son Transform) pour l'ESP.
    let get_transform = GET_TRANSFORM.load(Ordering::SeqCst);
    let get_position = GET_POSITION.load(Ordering::SeqCst);
    let unbox = OBJECT_UNBOX.load(Ordering::SeqCst);
    if get_transform.is_null() || get_position.is_null() || unbox.is_null() {
        return;
    }

    let mut exc: *mut c_void = ptr::null_mut();
    let transform = invoke(get_transform, camera, ptr::null_mut(), &mut exc);
    if transform.is_null() || !exc.is_null() {
        return;
    }
    let mut exc: *mut c_void = ptr::null_mut();
    let boxed = invoke(get_position, transform, ptr::null_mut(), &mut exc);
    if boxed.is_null() || !exc.is_null() {
        return;
    }
    let unbox: UnboxFn = std::mem::transmute(unbox);
    let pos = unbox(boxed) as *const f32;
    if !pos.is_null() {
        CAMERA_X_BITS.store((*pos).to_bits(), Ordering::Relaxed);
        CAMERA_Y_BITS.store((*pos.add(1)).to_bits(), Ordering::Relaxed);
    }
}
