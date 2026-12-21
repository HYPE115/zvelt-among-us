//! Anti-vote : empêche les autres joueurs de voter contre nous.
//!
//! Le hook de `MeetingHud.Update` réécrit chaque frame les votes dirigés
//! contre le joueur local en "skip" (253) avant que le dépouillement de
//! l'hôte ne soit fait.

use crate::detour::Detour;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};
use std::sync::OnceLock;

const SKIPPED_VOTE: u8 = 253; // PlayerVoteArea.SkippedVote

static ENABLED: AtomicBool = AtomicBool::new(false);
static HOOK: OnceLock<Detour<UpdateFn>> = OnceLock::new();

static STATIC_GET: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static LOCAL_PLAYER_FIELD: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static PLAYER_ID_OFFSET: AtomicUsize = AtomicUsize::new(0);
static PLAYER_STATES_OFFSET: AtomicUsize = AtomicUsize::new(0);
static VOTED_FOR_OFFSET: AtomicUsize = AtomicUsize::new(0);

// RVA de MeetingHud.Update (GameDump.hpp).
const MEETINGHUD_UPDATE: usize = 0x5FEAF0;

type StaticGetFn = unsafe extern "C" fn(*mut c_void, *mut c_void);
type UpdateFn = unsafe extern "C" fn(*mut c_void, *mut c_void);

pub fn set_enabled(value: bool) {
    ENABLED.store(value, Ordering::Relaxed);
}

pub fn provide_api(
    static_get: *mut c_void,
    local_player_field: *mut c_void,
    player_id_offset: usize,
    player_states_offset: usize,
    voted_for_offset: usize,
) {
    STATIC_GET.store(static_get, Ordering::SeqCst);
    LOCAL_PLAYER_FIELD.store(local_player_field, Ordering::SeqCst);
    PLAYER_ID_OFFSET.store(player_id_offset, Ordering::SeqCst);
    PLAYER_STATES_OFFSET.store(player_states_offset, Ordering::SeqCst);
    VOTED_FOR_OFFSET.store(voted_for_offset, Ordering::SeqCst);
}

/// # Safety
/// `module_base` doit être la base chargée de GameAssembly.dll.
pub unsafe fn install(module_base: usize) -> Result<(), String> {
    let target: UpdateFn = std::mem::transmute(module_base + MEETINGHUD_UPDATE);
    Detour::install(&HOOK, target, update_detour)
}

unsafe extern "C" fn update_detour(this: *mut c_void, method: *mut c_void) {
    if let Some(detour) = HOOK.get() {
        detour.call(this, method);
    }

    if !ENABLED.load(Ordering::Relaxed) || this.is_null() {
        return;
    }

    let static_get_ptr = STATIC_GET.load(Ordering::SeqCst);
    let local_field = LOCAL_PLAYER_FIELD.load(Ordering::SeqCst);
    let player_id_offset = PLAYER_ID_OFFSET.load(Ordering::SeqCst);
    let states_offset = PLAYER_STATES_OFFSET.load(Ordering::SeqCst);
    let voted_for_offset = VOTED_FOR_OFFSET.load(Ordering::SeqCst);

    if static_get_ptr.is_null()
        || local_field.is_null()
        || player_id_offset == 0
        || states_offset == 0
        || voted_for_offset == 0
    {
        return;
    }

    let static_get: StaticGetFn = std::mem::transmute(static_get_ptr);
    let mut local: *mut c_void = ptr::null_mut();
    static_get(local_field, &mut local as *mut _ as *mut c_void);
    if local.is_null() {
        return;
    }

    let local_id = *((local as *const u8).add(player_id_offset));

    let states =
        ((this as *const u8).add(states_offset) as *const *mut c_void).read_unaligned();
    if states.is_null() {
        return;
    }

    // Il2CppArray : longueur à 0x18, données à 0x20.
    let length = *((states as *const u8).add(0x18) as *const i32);
    if length <= 0 {
        return;
    }
    let data = (states as *const u8).add(0x20) as *const *mut c_void;

    for i in 0..(length as usize).min(64) {
        let area = *data.add(i);
        if area.is_null() {
            continue;
        }
        let voted_for = (area as *mut u8).add(voted_for_offset);
        if *voted_for == local_id {
            *voted_for = SKIPPED_VOTE;
        }
    }
}
