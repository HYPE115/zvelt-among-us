//! FFI Win32 minimal : modules, processus et injection de DLL.
//!
//! On évite volontairement une dépendance à `windows-sys` : seules quelques
//! fonctions de kernel32 sont déclarées à la main.

#![allow(non_snake_case)]

use anyhow::{anyhow, Result};
use std::ffi::{c_void, CString};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

pub type Handle = *mut c_void;
pub type Hmodule = *mut c_void;

const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;

const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;

const PROCESS_CREATE_THREAD: u32 = 0x0002;
const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
const PROCESS_VM_OPERATION: u32 = 0x0008;
const PROCESS_VM_WRITE: u32 = 0x0020;
const PROCESS_VM_READ: u32 = 0x0010;

const MEM_COMMIT: u32 = 0x1000;
const MEM_RESERVE: u32 = 0x2000;
const MEM_RELEASE: u32 = 0x8000;
const PAGE_READWRITE: u32 = 0x04;

#[repr(C)]
pub struct ProcessEntry32W {
    pub dw_size: u32,
    pub cnt_usage: u32,
    pub th32_process_id: u32,
    pub th32_default_heap_id: usize,
    pub th32_module_id: u32,
    pub cnt_threads: u32,
    pub th32_parent_process_id: u32,
    pub pc_pri_class_base: i32,
    pub dw_flags: u32,
    pub sz_exe_file: [u16; 260],
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleA(name: *const u8) -> Hmodule;
    fn GetProcAddress(module: Hmodule, name: *const u8) -> *mut c_void;
    pub fn DisableThreadLibraryCalls(module: Hmodule) -> i32;
    pub fn GetCurrentProcessId() -> u32;
    fn VirtualAlloc(addr: *mut c_void, size: usize, ty: u32, protect: u32) -> *mut c_void;
    fn VirtualFree(addr: *mut c_void, size: usize, ty: u32) -> i32;

    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn CloseHandle(h: Handle) -> i32;
    fn VirtualAllocEx(h: Handle, addr: *mut c_void, size: usize, ty: u32, protect: u32) -> *mut c_void;
    fn VirtualFreeEx(h: Handle, addr: *mut c_void, size: usize, ty: u32) -> i32;
    fn WriteProcessMemory(
        h: Handle,
        addr: *mut c_void,
        buf: *const c_void,
        size: usize,
        written: *mut usize,
    ) -> i32;
    fn CreateRemoteThread(
        h: Handle,
        attrs: *mut c_void,
        stack: usize,
        start: unsafe extern "system" fn(*mut c_void) -> u32,
        param: *mut c_void,
        flags: u32,
        tid: *mut u32,
    ) -> Handle;
    fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    fn GetExitCodeThread(h: Handle, code: *mut u32) -> i32;

    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Process32FirstW(snap: Handle, entry: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(snap: Handle, entry: *mut ProcessEntry32W) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(vk: i32) -> i16;
}

/// État d'une touche du clavier, même quand la fenêtre du menu n'a pas le focus.
pub fn key_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

/// Teste si on peut réserver une page exécutable à proximité d'une adresse
/// (ce que MinHook doit faire pour poser un trampoline).
pub fn probe_alloc_near(base: usize) -> bool {
    const MEM_COMMIT_RESERVE: u32 = 0x3000;
    const PAGE_EXECUTE_READWRITE: u32 = 0x40;
    const MEM_RELEASE: u32 = 0x8000;
    for delta in [0x0100_0000usize, 0x4000_0000, 0x7000_0000] {
        unsafe {
            let hint = (base + delta) as *mut c_void;
            let p = VirtualAlloc(hint, 0x1000, MEM_COMMIT_RESERVE, PAGE_EXECUTE_READWRITE);
            if !p.is_null() {
                VirtualFree(p, 0, MEM_RELEASE);
                return true;
            }
        }
    }
    false
}

/// Code virtuel de la touche Ctrl gauche.
pub const VK_LCONTROL: i32 = 0xA2;

/// Base d'un module déjà chargé dans le processus courant.
pub unsafe fn module_base(name: &str) -> Option<Hmodule> {
    let c = CString::new(name).ok()?;
    let h = GetModuleHandleA(c.as_ptr() as *const u8);
    (!h.is_null()).then_some(h)
}

/// Adresse d'un export dans un module chargé.
pub unsafe fn proc_address(module: Hmodule, name: &str) -> Option<*mut c_void> {
    let c = CString::new(name).ok()?;
    let p = GetProcAddress(module, c.as_ptr() as *const u8);
    (!p.is_null()).then_some(p)
}

fn wide_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// Cherche un processus par nom d'exécutable (ex. "Among Us.exe").
pub fn find_process(image_name: &str) -> Option<u32> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return None;
        }
        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;

        let mut found = None;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                if wide_to_string(&entry.sz_exe_file).eq_ignore_ascii_case(image_name) {
                    found = Some(entry.th32_process_id);
                    break;
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}

/// Injecte `dll` dans le processus `pid` via `CreateRemoteThread(LoadLibraryW)`.
pub fn inject(pid: u32, dll: &Path) -> Result<()> {
    let path = std::fs::canonicalize(dll)
        .map_err(|e| anyhow!("DLL not found ({}): {e}", dll.display()))?;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let size = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        let kernel32 = module_base("kernel32.dll").ok_or_else(|| anyhow!("kernel32 not found"))?;
        let load_library = proc_address(kernel32, "LoadLibraryW")
            .ok_or_else(|| anyhow!("LoadLibraryW not found"))?;

        let process = OpenProcess(
            PROCESS_CREATE_THREAD
                | PROCESS_QUERY_INFORMATION
                | PROCESS_VM_OPERATION
                | PROCESS_VM_WRITE
                | PROCESS_VM_READ,
            0,
            pid,
        );
        if process.is_null() {
            return Err(anyhow!(
                "OpenProcess failed: {} (try running as administrator if Among Us is elevated)",
                std::io::Error::last_os_error()
            ));
        }

        let remote = VirtualAllocEx(
            process,
            ptr::null_mut(),
            size,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        );
        if remote.is_null() {
            CloseHandle(process);
            return Err(anyhow!(
                "VirtualAllocEx failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        let mut written = 0usize;
        let ok = WriteProcessMemory(process, remote, wide.as_ptr().cast(), size, &mut written);
        if ok == 0 || written != size {
            VirtualFreeEx(process, remote, 0, MEM_RELEASE);
            CloseHandle(process);
            return Err(anyhow!(
                "WriteProcessMemory failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        let start: unsafe extern "system" fn(*mut c_void) -> u32 =
            std::mem::transmute(load_library);
        let thread = CreateRemoteThread(
            process,
            ptr::null_mut(),
            0,
            start,
            remote,
            0,
            ptr::null_mut(),
        );
        if thread.is_null() {
            VirtualFreeEx(process, remote, 0, MEM_RELEASE);
            CloseHandle(process);
            return Err(anyhow!(
                "CreateRemoteThread failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        WaitForSingleObject(thread, 10_000);
        let mut code = 0u32;
        GetExitCodeThread(thread, &mut code);

        CloseHandle(thread);
        VirtualFreeEx(process, remote, 0, MEM_RELEASE);
        CloseHandle(process);

        if code == 0 {
            return Err(anyhow!(
                "LoadLibraryW failed in the target process (invalid path or 32/64-bit DLL mismatch?)"
            ));
        }
    }

    Ok(())
}
