//! Rendu imgui en Direct3D 11, directement dans le swapchain du jeu.
//!
//! Il n'existe pas de backend D3D11 publié pour imgui-rs : on implémente ici
//! le renderer (shaders HLSL, buffers dynamiques, état de rendu), inspiré du
//! backend officiel `imgui_impl_dx11.cpp`.

use anyhow::{anyhow, Result};
use imgui::{DrawCmd, DrawData, DrawVert};
use std::ffi::c_void;
use std::mem::size_of;
use windows::core::PCSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

const VS_SRC: &str = r#"
cbuffer vertexBuffer : register(b0) {
    float4x4 ProjectionMatrix;
};
struct VS_INPUT {
    float2 pos : POSITION;
    float2 uv  : TEXCOORD0;
    float4 col : COLOR0;
};
struct PS_INPUT {
    float4 pos : SV_POSITION;
    float4 col : COLOR0;
    float2 uv  : TEXCOORD0;
};
PS_INPUT main(VS_INPUT input) {
    PS_INPUT output;
    output.pos = mul(ProjectionMatrix, float4(input.pos.xy, 0.f, 1.f));
    output.col = input.col;
    output.uv  = input.uv;
    return output;
}
"#;

const PS_SRC: &str = r#"
struct PS_INPUT {
    float4 pos : SV_POSITION;
    float4 col : COLOR0;
    float2 uv  : TEXCOORD0;
};
sampler sampler0;
Texture2D texture0;
float4 main(PS_INPUT input) : SV_Target {
    return input.col * texture0.Sample(sampler0, input.uv);
}
"#;

const VERTEX_STRIDE: u32 = size_of::<DrawVert>() as u32;

pub struct Renderer {
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    input_layout: ID3D11InputLayout,
    vb: Option<ID3D11Buffer>,
    ib: Option<ID3D11Buffer>,
    cb: ID3D11Buffer,
    blend: ID3D11BlendState,
    rasterizer: ID3D11RasterizerState,
    sampler: ID3D11SamplerState,
    font_srv: ID3D11ShaderResourceView,
    vb_capacity: usize,
    ib_capacity: usize,
}

impl Renderer {
    pub unsafe fn new(
        device: &ID3D11Device,
        font_pixels: &[u8],
        font_width: u32,
        font_height: u32,
    ) -> Result<Self> {
        let vs_blob = compile(VS_SRC, "main", "vs_5_0")?;
        let ps_blob = compile(PS_SRC, "main", "ps_5_0")?;
        let vs_bytes = blob_bytes(&vs_blob);
        let ps_bytes = blob_bytes(&ps_blob);

        let mut vs = None;
        device.CreateVertexShader(vs_bytes, None, Some(&mut vs))?;
        let vs = vs.ok_or_else(|| anyhow!("vertex shader not created"))?;

        let mut ps = None;
        device.CreatePixelShader(ps_bytes, None, Some(&mut ps))?;
        let ps = ps.ok_or_else(|| anyhow!("pixel shader not created"))?;

        let elems = [
            D3D11_INPUT_ELEMENT_DESC {
                SemanticName: PCSTR(b"POSITION\0".as_ptr()),
                SemanticIndex: 0,
                Format: DXGI_FORMAT_R32G32_FLOAT,
                InputSlot: 0,
                AlignedByteOffset: 0,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                InstanceDataStepRate: 0,
            },
            D3D11_INPUT_ELEMENT_DESC {
                SemanticName: PCSTR(b"TEXCOORD\0".as_ptr()),
                SemanticIndex: 0,
                Format: DXGI_FORMAT_R32G32_FLOAT,
                InputSlot: 0,
                AlignedByteOffset: 8,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                InstanceDataStepRate: 0,
            },
            D3D11_INPUT_ELEMENT_DESC {
                SemanticName: PCSTR(b"COLOR\0".as_ptr()),
                SemanticIndex: 0,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                InputSlot: 0,
                AlignedByteOffset: 16,
                InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                InstanceDataStepRate: 0,
            },
        ];
        let mut input_layout = None;
        device.CreateInputLayout(&elems, vs_bytes, Some(&mut input_layout))?;
        let input_layout = input_layout.ok_or_else(|| anyhow!("input layout not created"))?;

        // Tampon constant : la matrice de projection 4x4.
        let cb_desc = D3D11_BUFFER_DESC {
            ByteWidth: 64,
            Usage: D3D11_USAGE_DYNAMIC,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            MiscFlags: 0,
            StructureByteStride: 0,
        };
        let mut cb = None;
        device.CreateBuffer(&cb_desc, None, Some(&mut cb))?;
        let cb = cb.ok_or_else(|| anyhow!("constant buffer not created"))?;

        // État de blend : alpha classique d'imgui.
        let mut blend_desc = D3D11_BLEND_DESC::default();
        blend_desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: TRUE,
            SrcBlend: D3D11_BLEND_SRC_ALPHA,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: 0x0F,
        };
        let mut blend = None;
        device.CreateBlendState(&blend_desc, Some(&mut blend))?;
        let blend = blend.ok_or_else(|| anyhow!("blend state not created"))?;

        let rasterizer_desc = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: D3D11_CULL_NONE,
            FrontCounterClockwise: FALSE,
            DepthBias: 0,
            DepthBiasClamp: 0.0,
            SlopeScaledDepthBias: 0.0,
            DepthClipEnable: TRUE,
            ScissorEnable: TRUE,
            MultisampleEnable: FALSE,
            AntialiasedLineEnable: FALSE,
        };
        let mut rasterizer = None;
        device.CreateRasterizerState(&rasterizer_desc, Some(&mut rasterizer))?;
        let rasterizer = rasterizer.ok_or_else(|| anyhow!("rasterizer state not created"))?;

        let sampler_desc = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MipLODBias: 0.0,
            MaxAnisotropy: 1,
            ComparisonFunc: D3D11_COMPARISON_ALWAYS,
            BorderColor: [0.0; 4],
            MinLOD: 0.0,
            MaxLOD: f32::MAX,
        };
        let mut sampler = None;
        device.CreateSamplerState(&sampler_desc, Some(&mut sampler))?;
        let sampler = sampler.ok_or_else(|| anyhow!("sampler state not created"))?;

        // Texture de police.
        let tex_desc = D3D11_TEXTURE2D_DESC {
            Width: font_width,
            Height: font_height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: font_pixels.as_ptr() as *const c_void,
            SysMemPitch: font_width * 4,
            SysMemSlicePitch: 0,
        };
        let mut texture = None;
        device.CreateTexture2D(&tex_desc, Some(&init), Some(&mut texture))?;
        let texture = texture.ok_or_else(|| anyhow!("font texture not created"))?;

        let mut font_srv = None;
        device.CreateShaderResourceView(&texture, None, Some(&mut font_srv))?;
        let font_srv = font_srv.ok_or_else(|| anyhow!("font SRV not created"))?;

        Ok(Self {
            vs,
            ps,
            input_layout,
            vb: None,
            ib: None,
            cb,
            blend,
            rasterizer,
            sampler,
            font_srv,
            vb_capacity: 0,
            ib_capacity: 0,
        })
    }

    pub unsafe fn render(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        rtv: &ID3D11RenderTargetView,
        draw_data: &DrawData,
        width: u32,
        height: u32,
    ) -> Result<()> {
        let mut total_vtx = 0usize;
        let mut total_idx = 0usize;
        for list in draw_data.draw_lists() {
            total_vtx += list.vtx_buffer().len();
            total_idx += list.idx_buffer().len();
        }
        if total_vtx == 0 || width == 0 || height == 0 {
            return Ok(());
        }

        self.ensure_buffers(device, total_vtx, total_idx)?;

        // Copie des vertex/index dans les buffers dynamiques.
        let vb = self.vb.as_ref().unwrap();
        let ib = self.ib.as_ref().unwrap();

        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(vb, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
        let mut vtx_cursor = 0usize;
        for list in draw_data.draw_lists() {
            let src = list.vtx_buffer().as_ptr() as *const u8;
            let len = list.vtx_buffer().len() * size_of::<DrawVert>();
            std::ptr::copy_nonoverlapping(src, (mapped.pData as *mut u8).add(vtx_cursor), len);
            vtx_cursor += len;
        }
        context.Unmap(vb, 0);

        context.Map(ib, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
        let mut idx_cursor = 0usize;
        for list in draw_data.draw_lists() {
            let src = list.idx_buffer().as_ptr() as *const u8;
            let len = list.idx_buffer().len() * size_of::<imgui::DrawIdx>();
            std::ptr::copy_nonoverlapping(src, (mapped.pData as *mut u8).add(idx_cursor), len);
            idx_cursor += len;
        }
        context.Unmap(ib, 0);

        // Matrice de projection (origine en haut à gauche).
        context.Map(&self.cb, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
        let matrix = projection(width as f32, height as f32);
        std::ptr::copy_nonoverlapping(
            matrix.as_ptr(),
            mapped.pData as *mut f32,
            matrix.len(),
        );
        context.Unmap(&self.cb, 0);

        // Sauvegarde de l'état qu'on écrase.
        let mut old_rtv = [None; 1];
        let mut old_dsv: Option<ID3D11DepthStencilView> = None;
        context.OMGetRenderTargets(Some(&mut old_rtv), Some(&mut old_dsv));
        let mut old_viewport = [D3D11_VIEWPORT::default(); 1];
        let mut viewport_count = 1u32;
        context.RSGetViewports(&mut viewport_count, Some(old_viewport.as_mut_ptr()));

        // État de rendu imgui.
        context.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
        context.OMSetBlendState(&self.blend, None, u32::MAX);
        context.OMSetDepthStencilState(None, 0);
        context.RSSetState(&self.rasterizer);
        let viewport = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: width as f32,
            Height: height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        context.RSSetViewports(Some(&[viewport]));
        context.IASetInputLayout(&self.input_layout);
        context.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        context.VSSetShader(&self.vs, None);
        context.PSSetShader(&self.ps, None);
        context.VSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
        context.PSSetShaderResources(0, Some(&[Some(self.font_srv.clone())]));
        context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));

        let vb_arr = [self.vb.clone()];
        let strides = [VERTEX_STRIDE];
        let offsets = [0u32];
        context.IASetVertexBuffers(
            0,
            1,
            Some(vb_arr.as_ptr()),
            Some(strides.as_ptr()),
            Some(offsets.as_ptr()),
        );
        context.IASetIndexBuffer(self.ib.as_ref().unwrap(), DXGI_FORMAT_R16_UINT, 0);

        let mut vtx_base = 0i32;
        let mut idx_base = 0u32;
        for list in draw_data.draw_lists() {
            for command in list.commands() {
                match command {
                    DrawCmd::Elements { count, cmd_params } => {
                        let clip = cmd_params.clip_rect;
                        let x = clip[0].max(0.0);
                        let y = clip[1].max(0.0);
                        let w = (clip[2].min(width as f32) - x).max(0.0);
                        let h = (clip[3].min(height as f32) - y).max(0.0);
                        if w <= 0.0 || h <= 0.0 {
                            continue;
                        }
                        let rect = RECT {
                            left: x as i32,
                            top: y as i32,
                            right: (x + w) as i32,
                            bottom: (y + h) as i32,
                        };
                        context.RSSetScissorRects(Some(&[rect]));
                        context.DrawIndexed(
                            count as u32,
                            idx_base + cmd_params.idx_offset as u32,
                            vtx_base + cmd_params.vtx_offset as i32,
                        );
                    }
                    DrawCmd::ResetRenderState => {
                        context.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
                        context.OMSetBlendState(&self.blend, None, u32::MAX);
                        context.OMSetDepthStencilState(None, 0);
                        context.RSSetState(&self.rasterizer);
                        context.RSSetViewports(Some(&[viewport]));
                        context.IASetInputLayout(&self.input_layout);
                        context.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                        context.VSSetShader(&self.vs, None);
                        context.PSSetShader(&self.ps, None);
                        context.VSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
                        context.PSSetShaderResources(0, Some(&[Some(self.font_srv.clone())]));
                        context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
                    }
                    DrawCmd::RawCallback { .. } => {}
                }
            }
            vtx_base += list.vtx_buffer().len() as i32;
            idx_base += list.idx_buffer().len() as u32;
        }

        // Restauration minimale de l'état du jeu.
        context.OMSetRenderTargets(Some(&old_rtv), old_dsv.as_ref());
        if viewport_count > 0 {
            context.RSSetViewports(Some(&old_viewport[..viewport_count as usize]));
        }

        Ok(())
    }

    unsafe fn ensure_buffers(
        &mut self,
        device: &ID3D11Device,
        vtx_count: usize,
        idx_count: usize,
    ) -> Result<()> {
        let vtx_bytes = vtx_count * size_of::<DrawVert>();
        let idx_bytes = idx_count * size_of::<imgui::DrawIdx>();

        if self.vb.is_none() || self.vb_capacity < vtx_bytes {
            self.vb_capacity = vtx_bytes + vtx_bytes / 2 + 512;
            let desc = D3D11_BUFFER_DESC {
                ByteWidth: self.vb_capacity as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                MiscFlags: 0,
                StructureByteStride: 0,
            };
            self.vb = None;
            device.CreateBuffer(&desc, None, Some(&mut self.vb))?;
        }

        if self.ib.is_none() || self.ib_capacity < idx_bytes {
            self.ib_capacity = idx_bytes + idx_bytes / 2 + 512;
            let desc = D3D11_BUFFER_DESC {
                ByteWidth: self.ib_capacity as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_INDEX_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                MiscFlags: 0,
                StructureByteStride: 0,
            };
            self.ib = None;
            device.CreateBuffer(&desc, None, Some(&mut self.ib))?;
        }

        Ok(())
    }
}

fn projection(width: f32, height: f32) -> [f32; 16] {
    let (l, r, t, b) = (0.0f32, width, 0.0f32, height);
    [
        2.0 / (r - l),
        0.0,
        0.0,
        0.0,
        0.0,
        2.0 / (t - b),
        0.0,
        0.0,
        0.0,
        0.0,
        0.5,
        0.0,
        (r + l) / (l - r),
        (t + b) / (b - t),
        0.5,
        1.0,
    ]
}

unsafe fn compile(src: &str, entry: &str, target: &str) -> Result<ID3DBlob> {
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    let entry = CStringLike::new(entry);
    let target = CStringLike::new(target);

    let result = D3DCompile(
        src.as_ptr() as *const c_void,
        src.len(),
        None::<&PCSTR>,
        None,
        None::<&ID3DInclude>,
        PCSTR(entry.as_ptr()),
        PCSTR(target.as_ptr()),
        0,
        0,
        &mut code,
        Some(&mut errors),
    );

    match (result, code) {
        (Ok(()), Some(code)) => Ok(code),
        _ => {
            let msg = errors
                .as_ref()
                .map(|e| String::from_utf8_lossy(blob_bytes(e)).to_string())
                .unwrap_or_else(|| "D3DCompile failed".to_string());
            Err(anyhow!("shader compilation: {msg}"))
        }
    }
}

fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    unsafe {
        std::slice::from_raw_parts(
            blob.GetBufferPointer() as *const u8,
            blob.GetBufferSize(),
        )
    }
}

/// Petite aide pour garder une chaîne C en vie le temps de l'appel.
struct CStringLike(Vec<u8>);

impl CStringLike {
    fn new(s: &str) -> Self {
        let mut v = s.as_bytes().to_vec();
        v.push(0);
        Self(v)
    }
    fn as_ptr(&self) -> *const u8 {
        self.0.as_ptr()
    }
}

pub use windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext as D3dContext;
pub use windows::Win32::Graphics::Direct3D11::ID3D11Device as D3dDevice;
