//! Hook de `IDXGISwapChain::Present` + couche imgui interne.
//!
//! Le menu est dessiné directement dans la fenêtre d'Among Us (D3D11), sans
//! seconde fenêtre. L'entrée (souris/clavier) est interceptée via le WndProc
//! du jeu quand le menu est visible.

use crate::d3d11::Renderer;
use crate::menu::{self, Prefs};
use crate::state::SharedState;
use anyhow::{anyhow, Result};
use imgui::{BackendFlags, Context as ImguiContext, Key, MouseButton, TextureId};
use minhook::MinHook;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use windows::core::Interface;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

type PresentFn = unsafe extern "system" fn(*mut c_void, u32, u32) -> i32;

static ORIGINAL_PRESENT: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static PREV_WNDPROC: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static MENU_VISIBLE: AtomicBool = AtomicBool::new(false);
static SHARED: OnceLock<SharedState> = OnceLock::new();
static INPUT_QUEUE: OnceLock<Mutex<Vec<InputEvent>>> = OnceLock::new();

/// Couche imgui vivante. Accédée uniquement depuis le thread de rendu.
static mut LAYER: *mut Layer = ptr::null_mut();

#[derive(Clone, Copy)]
enum InputEvent {
    MousePos([f32; 2]),
    MouseButton(MouseButton, bool),
    Wheel(f32),
    Key(Key, bool),
    Char(char),
}

// ---------------------------------------------------------------------------
// Installation du hook
// ---------------------------------------------------------------------------

pub fn install_present_hook(shared: SharedState) -> Result<()> {
    let _ = SHARED.set(shared);
    let _ = INPUT_QUEUE.set(Mutex::new(Vec::new()));

    unsafe {
        let present = present_address()?;
        tracing::info!("IDXGISwapChain::Present @ {present:p}");

        let original = MinHook::create_hook(present, present_detour as *mut c_void)
            .map_err(|e| anyhow!("MH_CreateHook failed: {e}"))?;
        ORIGINAL_PRESENT.store(original, Ordering::SeqCst);

        MinHook::enable_hook(present).map_err(|e| anyhow!("MH_EnableHook failed: {e}"))?;
    }

    Ok(())
}

/// Récupère l'adresse de `Present` via un swapchain jetable.
unsafe fn present_address() -> Result<*mut c_void> {
    let instance = GetModuleHandleW(None)?;
    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        windows::core::w!("STATIC"),
        windows::core::w!("zvelt-dummy"),
        WINDOW_STYLE(0),
        0,
        0,
        8,
        8,
        None,
        None,
        HINSTANCE(instance.0),
        None,
    )?;

    let desc = DXGI_SWAP_CHAIN_DESC {
        BufferDesc: DXGI_MODE_DESC {
            Width: 8,
            Height: 8,
            RefreshRate: DXGI_RATIONAL {
                Numerator: 60,
                Denominator: 1,
            },
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            ScanlineOrdering: DXGI_MODE_SCANLINE_ORDER_UNSPECIFIED,
            Scaling: DXGI_MODE_SCALING_UNSPECIFIED,
        },
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 1,
        OutputWindow: hwnd,
        Windowed: TRUE,
        SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
        Flags: 0,
    };

    let mut swapchain: Option<IDXGISwapChain> = None;
    let mut device: Option<ID3D11Device> = None;
    let mut context: Option<ID3D11DeviceContext> = None;
    let mut feature = D3D_FEATURE_LEVEL_11_0;

    D3D11CreateDeviceAndSwapChain(
        None,
        D3D_DRIVER_TYPE_HARDWARE,
        HMODULE::default(),
        D3D11_CREATE_DEVICE_FLAG(0),
        Some(&[D3D_FEATURE_LEVEL_11_0]),
        D3D11_SDK_VERSION,
        Some(&desc),
        Some(&mut swapchain),
        Some(&mut device),
        Some(&mut feature),
        Some(&mut context),
    )?;

    let swapchain = swapchain.ok_or_else(|| anyhow!("dummy swapchain not created"))?;
    let vtable = *(swapchain.as_raw() as *const *const *const c_void);
    let present = *vtable.add(8) as *mut c_void;

    drop(swapchain);
    drop(device);
    drop(context);
    let _ = DestroyWindow(hwnd);

    Ok(present)
}

// ---------------------------------------------------------------------------
// Detour de Present
// ---------------------------------------------------------------------------

unsafe extern "system" fn present_detour(swapchain: *mut c_void, sync: u32, flags: u32) -> i32 {
    if LAYER.is_null() {
        if let Some(shared) = SHARED.get() {
            match Layer::new(swapchain, shared.clone(), true) {
                Ok(layer) => LAYER = Box::into_raw(Box::new(layer)),
                Err(e) => tracing::error!("initialisation du menu interne : {e}"),
            }
        }
    }

    if !LAYER.is_null() {
        if let Some(sc) = IDXGISwapChain::from_raw_borrowed(&swapchain) {
            if let Err(e) = (*LAYER).frame_and_render(sc) {
                tracing::error!("rendu du menu : {e}");
            }
        }
    }

    let original: PresentFn = std::mem::transmute(ORIGINAL_PRESENT.load(Ordering::SeqCst));
    original(swapchain, sync, flags)
}

// ---------------------------------------------------------------------------
// Entrée : WndProc
// ---------------------------------------------------------------------------

/// Enregistre les messages d'entrée dans la file imgui.
/// Retourne `true` si le message doit être avalé (menu ouvert).
unsafe fn queue_input(msg: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    let visible = MENU_VISIBLE.load(Ordering::SeqCst);
    let Some(queue) = INPUT_QUEUE.get() else {
        return false;
    };

    // La position de la souris est utile même menu fermé (pour l'ouverture).
    if msg == WM_MOUSEMOVE {
        let v = lparam.0 as u32;
        let pos = [
            (v & 0xFFFF) as i16 as f32,
            ((v >> 16) & 0xFFFF) as i16 as f32,
        ];
        if let Ok(mut q) = queue.lock() {
            if visible {
                q.push(InputEvent::MousePos(pos));
            } else if q.len() < 8 {
                q.push(InputEvent::MousePos(pos));
            }
        }
        return visible;
    }

    if !visible {
        return false;
    }

    let mut events: Vec<InputEvent> = Vec::new();
    match msg {
        WM_LBUTTONDOWN => events.push(InputEvent::MouseButton(MouseButton::Left, true)),
        WM_LBUTTONUP => events.push(InputEvent::MouseButton(MouseButton::Left, false)),
        WM_RBUTTONDOWN => events.push(InputEvent::MouseButton(MouseButton::Right, true)),
        WM_RBUTTONUP => events.push(InputEvent::MouseButton(MouseButton::Right, false)),
        WM_MBUTTONDOWN => events.push(InputEvent::MouseButton(MouseButton::Middle, true)),
        WM_MBUTTONUP => events.push(InputEvent::MouseButton(MouseButton::Middle, false)),
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 as u32 >> 16) & 0xFFFF) as i16 as f32 / 120.0;
            events.push(InputEvent::Wheel(delta));
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if let Some(key) = vk_to_imgui(wparam.0 as u32) {
                events.push(InputEvent::Key(key, true));
            }
        }
        WM_KEYUP | WM_SYSKEYUP => {
            if let Some(key) = vk_to_imgui(wparam.0 as u32) {
                events.push(InputEvent::Key(key, false));
            }
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wparam.0 as u32) {
                events.push(InputEvent::Char(c));
            }
        }
        _ => {}
    }

    let consumed = !events.is_empty();
    if consumed {
        if let Ok(mut q) = queue.lock() {
            q.extend(events);
        }
    }

    // Les relâchements (touches/boutons) sont toujours transmis au jeu :
    // sinon une touche maintenue avant l'ouverture du menu reste "enfoncée"
    // et le personnage continue de marcher.
    let release = matches!(
        msg,
        WM_KEYUP | WM_SYSKEYUP | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP
    );
    consumed && !release
}

unsafe extern "system" fn hooked_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if queue_input(msg, wparam, lparam) {
        return LRESULT(0);
    }
    let old: WNDPROC = std::mem::transmute(PREV_WNDPROC.load(Ordering::SeqCst));
    CallWindowProcW(old, hwnd, msg, wparam, lparam)
}

fn vk_to_imgui(vk: u32) -> Option<Key> {
    // Lettres A-Z (valeurs contiguës dans l'enum imgui).
    if (0x41..=0x5A).contains(&vk) {
        return Some(unsafe { std::mem::transmute::<u32, Key>(Key::A as u32 + (vk - 0x41)) });
    }
    // Chiffres 0-9.
    if (0x30..=0x39).contains(&vk) {
        return Some(unsafe {
            std::mem::transmute::<u32, Key>(Key::Alpha0 as u32 + (vk - 0x30))
        });
    }
    Some(match vk {
        0x25 => Key::LeftArrow,
        0x26 => Key::UpArrow,
        0x27 => Key::RightArrow,
        0x28 => Key::DownArrow,
        0x0D => Key::Enter,
        0x1B => Key::Escape,
        0x20 => Key::Space,
        0x08 => Key::Backspace,
        0x09 => Key::Tab,
        0x2E => Key::Delete,
        0x24 => Key::Home,
        0x23 => Key::End,
        0x21 => Key::PageUp,
        0x22 => Key::PageDown,
        0x10 => Key::LeftShift,
        0x11 => Key::LeftCtrl,
        0x12 => Key::LeftAlt,
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Couche imgui
// ---------------------------------------------------------------------------

struct Layer {
    ctx: ImguiContext,
    renderer: Renderer,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    shared: SharedState,
    prefs: Prefs,
    last_frame: Instant,
    toggle_down: bool,
    rtv: Option<ID3D11RenderTargetView>,
    rtv_tex: usize,
    rtv_size: (u32, u32),
    hwnd: HWND,
}

impl Layer {
    unsafe fn new(swapchain: *mut c_void, shared: SharedState, hook_wndproc: bool) -> Result<Self> {
        let sc = IDXGISwapChain::from_raw_borrowed(&swapchain)
            .ok_or_else(|| anyhow!("swapchain invalide"))?;
        let device: ID3D11Device = sc.GetDevice()?;
        let context = device.GetImmediateContext()?;
        let desc = sc.GetDesc()?;
        let hwnd = desc.OutputWindow;

        let mut ctx = ImguiContext::create();
        ctx.set_ini_filename(None);
        menu::apply_style(&mut ctx);
        ctx.io_mut().backend_flags |= BackendFlags::RENDERER_HAS_VTX_OFFSET;

        let (font_w, font_h, font_pixels) = {
            let texture = ctx.fonts().build_rgba32_texture();
            (texture.width, texture.height, texture.data.to_vec())
        };
        ctx.fonts().tex_id = TextureId::new(0);

        let renderer = Renderer::new(&device, &font_pixels, font_w, font_h)?;

        if hook_wndproc && !hwnd.0.is_null() {
            let old = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, hooked_wndproc as *const () as usize as isize);
            PREV_WNDPROC.store(old as *mut c_void, Ordering::SeqCst);
        }

        Ok(Self {
            ctx,
            renderer,
            device,
            context,
            shared,
            prefs: Prefs::default(),
            last_frame: Instant::now(),
            toggle_down: false,
            rtv: None,
            rtv_tex: 0,
            rtv_size: (0, 0),
            hwnd,
        })
    }

    fn frame_and_render(&mut self, swapchain: &IDXGISwapChain) -> Result<()> {
        crate::menu::sync_modules(&mut self.prefs);
        unsafe {
            // Bascule du menu avec Ctrl gauche.
            let toggle = (GetAsyncKeyState(VK_LCONTROL.0 as i32) as u16 & 0x8000) != 0;
            if toggle && !self.toggle_down {
                let visible = !MENU_VISIBLE.load(Ordering::SeqCst);
                MENU_VISIBLE.store(visible, Ordering::SeqCst);
                if visible {
                    // place la souris à sa position actuelle pour imgui
                    let mut pt = POINT::default();
                    if GetCursorPos(&mut pt).is_ok() {
                        let _ = ScreenToClient(self.hwnd, &mut pt);
                        if let Some(q) = INPUT_QUEUE.get() {
                            if let Ok(mut q) = q.lock() {
                                q.push(InputEvent::MousePos([pt.x as f32, pt.y as f32]));
                            }
                        }
                    }
                }
            }
            self.toggle_down = toggle;

            let visible = MENU_VISIBLE.load(Ordering::SeqCst);
            if !visible {
                if let Some(q) = INPUT_QUEUE.get() {
                    if let Ok(mut q) = q.lock() {
                        q.clear();
                    }
                }
                // Rien à dessiner : on ne paie pas une frame imgui.
                if !self.prefs.esp_players {
                    self.last_frame = Instant::now();
                    return Ok(());
                }
            }

            let desc = swapchain.GetDesc()?;
            let width = desc.BufferDesc.Width.max(1);
            let height = desc.BufferDesc.Height.max(1);

            // Render target view du backbuffer. Le buffer peut changer à chaque
            // frame (swapchain flip model), on compare donc le pointeur.
            let buffer: ID3D11Texture2D = swapchain.GetBuffer(0)?;
            let mut tex_desc = D3D11_TEXTURE2D_DESC::default();
            buffer.GetDesc(&mut tex_desc);
            let tex_ptr = buffer.as_raw() as usize;
            if self.rtv.is_none() || self.rtv_tex != tex_ptr {
                self.rtv = None;
                let resource: ID3D11Resource = buffer.cast()?;
                let mut rtv = None;
                self.device
                    .CreateRenderTargetView(&resource, None, Some(&mut rtv))?;
                self.rtv = rtv;
                self.rtv_tex = tex_ptr;
                self.rtv_size = (tex_desc.Width, tex_desc.Height);
            }
            let rtv = self
                .rtv
                .clone()
                .ok_or_else(|| anyhow!("render target view indisponible"))?;

            // Entrées accumulées par le WndProc.
            {
                let io = self.ctx.io_mut();
                io.display_size = [width as f32, height as f32];
                io.display_framebuffer_scale = [1.0, 1.0];
                let now = Instant::now();
                io.delta_time = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
                self.last_frame = now;

                if visible {
                    if let Some(q) = INPUT_QUEUE.get() {
                        if let Ok(mut q) = q.lock() {
                            for event in q.drain(..) {
                                match event {
                                    InputEvent::MousePos(p) => io.add_mouse_pos_event(p),
                                    InputEvent::MouseButton(b, down) => {
                                        io.add_mouse_button_event(b, down)
                                    }
                                    InputEvent::Wheel(d) => io.add_mouse_wheel_event([0.0, d]),
                                    InputEvent::Key(k, down) => io.add_key_event(k, down),
                                    InputEvent::Char(c) => io.add_input_character(c),
                                }
                            }
                        }
                    }
                }
            }

            let ui = self.ctx.frame();
            menu::draw(&ui, &self.shared, &mut self.prefs, visible);
            if self.prefs.close_requested {
                self.prefs.close_requested = false;
                MENU_VISIBLE.store(false, Ordering::SeqCst);
            }
            let draw_data = self.ctx.render();

            // Pas de clear : on dessine par-dessus l'image déjà rendue par le
            // jeu (sinon on obtient un écran opaque à la place du jeu).
            self.renderer
                .render(&self.device, &self.context, &rtv, draw_data, width, height)?;
        }

        Ok(())
    }
}
