//! Shader Warm-up and PSO Pre-compilation for Zero Stutter

use windows::{
    core::{Interface, Result as WindowsResult},
    Win32::Foundation::*,
    Win32::Graphics::Direct3D::*,
    Win32::Graphics::Direct3D12::*,
    Win32::Graphics::Dxgi::Common::*,
};
use crate::{CoreError, CoreResult, device::D3D12Device, config::GraphicsConfig};
use std::mem::ManuallyDrop;
use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use std::path::Path;
use tracing::{info, warn, debug, trace};
use tokio::sync::mpsc;

/// Shader warm-up progress callback
pub type ProgressCallback = Box<dyn Fn(f32, &str) + Send + Sync>;

/// PSO cache entry
#[derive(Debug, Clone)]
struct PsoCacheEntry {
    pso: ID3D12PipelineState,
    desc_hash: u64,
    compile_time_ms: u32,
}

/// Shader Warm-up Manager
pub struct ShaderWarmup {
    device: Arc<D3D12Device>,
    config: GraphicsConfig,
    pso_cache: Arc<Mutex<HashMap<u64, PsoCacheEntry>>>,
    shader_cache_path: std::path::PathBuf,
    progress_tx: Option<mpsc::Sender<(f32, String)>>,
}

impl ShaderWarmup {
    pub fn new(device: Arc<D3D12Device>, config: &GraphicsConfig, shader_cache_path: &Path) -> CoreResult<Self> {
        std::fs::create_dir_all(shader_cache_path)?;
        
        Ok(Self {
            device,
            config: config.clone(),
            pso_cache: Arc::new(Mutex::new(HashMap::new())),
            shader_cache_path: shader_cache_path.to_path_buf(),
            progress_tx: None,
        })
    }

    /// Set progress callback channel
    pub fn set_progress_channel(&mut self, tx: mpsc::Sender<(f32, String)>) {
        self.progress_tx = Some(tx);
    }

    /// Run complete shader warm-up
    pub async fn warmup(&mut self) -> CoreResult<WarmupStats> {
        info!("Starting shader warm-up...");
        let start_time = std::time::Instant::now();
        let mut stats = WarmupStats::default();

        // 1. Warm up standard graphics PSOs
        self.report_progress(0.1, "Compiling standard graphics PSOs...");
        stats.graphics_psos += self.warmup_graphics_psos().await?;

        // 2. Warm up compute PSOs
        self.report_progress(0.3, "Compiling compute PSOs...");
        stats.compute_psos += self.warmup_compute_psos().await?;

        // 3. Warm up ray tracing PSOs (if enabled)
        if self.config.ray_tracing {
            self.report_progress(0.5, "Compiling ray tracing PSOs...");
            stats.rt_psos += self.warmup_raytracing_psos().await?;
        }

        // 4. Warm up mesh shader PSOs (if supported)
        self.report_progress(0.7, "Compiling mesh shader PSOs...");
        stats.mesh_psos += self.warmup_mesh_psos().await?;

        // 5. Warm up sampler feedback PSOs (for texture streaming)
        self.report_progress(0.8, "Compiling sampler feedback PSOs...");
        stats.feedback_psos += self.warmup_feedback_psos().await?;

        // 6. Save PSO cache
        self.report_progress(0.9, "Saving PSO cache...");
        self.save_pso_cache().await?;

        self.report_progress(1.0, "Shader warm-up complete!");
        
        stats.total_time_ms = start_time.elapsed().as_millis() as u32;
        info!("Shader warm-up completed in {} ms: {} graphics, {} compute, {} RT, {} mesh, {} feedback PSOs",
              stats.total_time_ms, stats.graphics_psos, stats.compute_psos, stats.rt_psos, stats.mesh_psos, stats.feedback_psos);
        
        Ok(stats)
    }

    /// Warm up standard graphics pipeline state objects
    async fn warmup_graphics_psos(&self) -> CoreResult<u32> {
        let mut count = 0u32;
        let device = &self.device.device;

        // Common blend states
        let blend_states = [
            (D3D12_BLEND_OP_ADD, D3D12_BLEND_ONE, D3D12_BLEND_ZERO),      // Opaque
            (D3D12_BLEND_OP_ADD, D3D12_BLEND_SRC_ALPHA, D3D12_BLEND_INV_SRC_ALPHA), // Alpha blend
            (D3D12_BLEND_OP_ADD, D3D12_BLEND_ONE, D3D12_BLEND_ONE),        // Additive
        ];

        // Common depth states
        let depth_states = [
            (true, D3D12_COMPARISON_FUNC_LESS),   // Standard depth test
            (false, D3D12_COMPARISON_FUNC_ALWAYS), // No depth test
            (true, D3D12_COMPARISON_FUNC_LESS_EQUAL), // Depth equal
        ];

        // Common rasterizer states
        let rasterizer_states = [
            (D3D12_FILL_MODE_SOLID, D3D12_CULL_MODE_BACK),   // Standard
            (D3D12_FILL_MODE_SOLID, D3D12_CULL_MODE_NONE),   // No cull
            (D3D12_FILL_MODE_WIREFRAME, D3D12_CULL_MODE_BACK), // Wireframe
        ];

        // Sample shaders (in real implementation, load from bytecode files)
        let vs_bytecode = self.get_vertex_shader_bytecode()?;
        let ps_bytecode = self.get_pixel_shader_bytecode()?;

        for (blend_op, src_blend, dest_blend) in blend_states {
            for (depth_enable, depth_func) in depth_states {
                for (fill_mode, cull_mode) in rasterizer_states {
                    let pso_desc = self.create_graphics_pso_desc(
                        &vs_bytecode,
                        &ps_bytecode,
                        blend_op, src_blend, dest_blend,
                        depth_enable, depth_func,
                        fill_mode, cull_mode,
                    )?;

                    let hash = self.hash_pso_desc(&pso_desc);
                    if !self.pso_cache.lock().unwrap().contains_key(&hash) {
                        let pso = self.create_pso(&pso_desc)?;
                        self.pso_cache.lock().unwrap().insert(hash, PsoCacheEntry {
                            pso,
                            desc_hash: hash,
                            compile_time_ms: 0, // Would measure actual time
                        });
                        count += 1;
                    }
                }
            }
        }

        Ok(count)
    }

    /// Warm up compute pipeline state objects
    async fn warmup_compute_psos(&self) -> CoreResult<u32> {
        let mut count = 0u32;
        let device = &self.device.device;

        // Common compute shaders: mip generation, texture compression, culling, etc.
        let cs_shaders = [
            "mip_generation",
            "texture_compression_bc1",
            "texture_compression_bc7",
            "frustum_culling",
            "occlusion_culling",
            "particle_simulation",
            "post_process_tonemap",
            "post_process_bloom",
        ];

        for shader_name in cs_shaders {
            if let Ok(cs_bytecode) = self.load_compute_shader(shader_name) {
            let pso_desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: ManuallyDrop::new(None),
                CS: D3D12_SHADER_BYTECODE {
                    pShaderBytecode: cs_bytecode.as_ptr() as *const _,
                    BytecodeLength: cs_bytecode.len(),
                },
                Flags: D3D12_PIPELINE_STATE_FLAG_NONE,
                NodeMask: 0,
                CachedPSO: D3D12_CACHED_PIPELINE_STATE::default(),
            };

                let hash = self.hash_compute_pso_desc(&pso_desc);
                if !self.pso_cache.lock().unwrap().contains_key(&hash) {
                    let pso = unsafe { device.CreateComputePipelineState(&pso_desc)? };
                    self.pso_cache.lock().unwrap().insert(hash, PsoCacheEntry {
                        pso,
                        desc_hash: hash,
                        compile_time_ms: 0,
                    });
                    count += 1;
                }
            }
        }

        Ok(count)
    }

    /// Warm up ray tracing pipeline state objects
    async fn warmup_raytracing_psos(&self) -> CoreResult<u32> {
        // Ray tracing PSO compilation is complex - placeholder
        // Would create RTPSO with ray generation, miss, hit groups
        Ok(0)
    }

    /// Warm up mesh shader pipeline state objects
    async fn warmup_mesh_psos(&self) -> CoreResult<u32> {
        // Mesh shader PSO compilation - placeholder
        Ok(0)
    }

    /// Warm up sampler feedback PSOs for texture streaming
    async fn warmup_feedback_psos(&self) -> CoreResult<u32> {
        // Sampler feedback for mip streaming - placeholder
        Ok(0)
    }

    /// Create graphics PSO description
    fn create_graphics_pso_desc(
        &self,
        vs_bytecode: &[u8],
        ps_bytecode: &[u8],
        blend_op: D3D12_BLEND_OP,
        src_blend: D3D12_BLEND,
        dest_blend: D3D12_BLEND,
        depth_enable: bool,
        depth_func: D3D12_COMPARISON_FUNC,
        fill_mode: D3D12_FILL_MODE,
        cull_mode: D3D12_CULL_MODE,
    ) -> CoreResult<D3D12_GRAPHICS_PIPELINE_STATE_DESC> {
        let blend_desc = D3D12_BLEND_DESC {
            AlphaToCoverageEnable: false.into(),
            IndependentBlendEnable: false.into(),
            RenderTarget: [D3D12_RENDER_TARGET_BLEND_DESC {
                BlendEnable: (src_blend != D3D12_BLEND_ONE || dest_blend != D3D12_BLEND_ZERO).into(),
                LogicOpEnable: false.into(),
                SrcBlend: src_blend,
                DestBlend: dest_blend,
                BlendOp: blend_op,
                SrcBlendAlpha: D3D12_BLEND_ONE,
                DestBlendAlpha: D3D12_BLEND_ZERO,
                BlendOpAlpha: D3D12_BLEND_OP_ADD,
                LogicOp: D3D12_LOGIC_OP_NOOP,
                RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            }, D3D12_RENDER_TARGET_BLEND_DESC::default(), D3D12_RENDER_TARGET_BLEND_DESC::default(), 
              D3D12_RENDER_TARGET_BLEND_DESC::default(), D3D12_RENDER_TARGET_BLEND_DESC::default(), 
              D3D12_RENDER_TARGET_BLEND_DESC::default(), D3D12_RENDER_TARGET_BLEND_DESC::default(), 
              D3D12_RENDER_TARGET_BLEND_DESC::default()],
        };

        let depth_stencil_desc = D3D12_DEPTH_STENCIL_DESC {
            DepthEnable: depth_enable.into(),
            DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
            DepthFunc: depth_func,
            StencilEnable: false.into(),
            StencilReadMask: D3D12_DEFAULT_STENCIL_READ_MASK as u8,
            StencilWriteMask: D3D12_DEFAULT_STENCIL_WRITE_MASK as u8,
            FrontFace: D3D12_DEPTH_STENCILOP_DESC::default(),
            BackFace: D3D12_DEPTH_STENCILOP_DESC::default(),
        };

        let rasterizer_desc = D3D12_RASTERIZER_DESC {
            FillMode: fill_mode,
            CullMode: cull_mode,
            FrontCounterClockwise: false.into(),
            DepthBias: D3D12_DEFAULT_DEPTH_BIAS,
            DepthBiasClamp: D3D12_DEFAULT_DEPTH_BIAS_CLAMP,
            SlopeScaledDepthBias: D3D12_DEFAULT_SLOPE_SCALED_DEPTH_BIAS,
            DepthClipEnable: true.into(),
            MultisampleEnable: false.into(),
            AntialiasedLineEnable: false.into(),
            ForcedSampleCount: 0,
            ConservativeRaster: D3D12_CONSERVATIVE_RASTERIZATION_MODE_OFF,
        };

        let input_layout = D3D12_INPUT_LAYOUT_DESC {
            pInputElementDescs: std::ptr::null(),
            NumElements: 0,
        };

        let pso_desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: ManuallyDrop::new(None),
            VS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: vs_bytecode.as_ptr() as *const _,
                BytecodeLength: vs_bytecode.len(),
            },
            PS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: ps_bytecode.as_ptr() as *const _,
                BytecodeLength: ps_bytecode.len(),
            },
            DS: D3D12_SHADER_BYTECODE::default(),
            HS: D3D12_SHADER_BYTECODE::default(),
            GS: D3D12_SHADER_BYTECODE::default(),
            StreamOutput: D3D12_STREAM_OUTPUT_DESC::default(),
            BlendState: blend_desc,
            SampleMask: u32::MAX,
            RasterizerState: rasterizer_desc,
            DepthStencilState: depth_stencil_desc,
            InputLayout: input_layout,
            IBStripCutValue: D3D12_INDEX_BUFFER_STRIP_CUT_VALUE_DISABLED,
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            RTVFormats: [DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_UNKNOWN, DXGI_FORMAT_UNKNOWN, DXGI_FORMAT_UNKNOWN, DXGI_FORMAT_UNKNOWN, DXGI_FORMAT_UNKNOWN, DXGI_FORMAT_UNKNOWN, DXGI_FORMAT_UNKNOWN],
            DSVFormat: DXGI_FORMAT_D32_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            NodeMask: 0,
            CachedPSO: D3D12_CACHED_PIPELINE_STATE::default(),
            Flags: D3D12_PIPELINE_STATE_FLAG_NONE,
        };

        Ok(pso_desc)
    }

    /// Create PSO from description
    fn create_pso(&self, desc: &D3D12_GRAPHICS_PIPELINE_STATE_DESC) -> CoreResult<ID3D12PipelineState> {
        // Create a pipeline state stream description
        // The stream desc contains a pointer to the graphics pipeline state desc
        // We need to create a D3D12_PIPELINE_STATE_STREAM_DESC with the graphics desc as the first subobject
        let stream_desc = D3D12_PIPELINE_STATE_STREAM_DESC {
            pPipelineStateSubobjectStream: desc as *const _ as *mut std::ffi::c_void,
            SizeInBytes: std::mem::size_of::<D3D12_GRAPHICS_PIPELINE_STATE_DESC>(),
        };
        let pso = unsafe { self.device.device.CreatePipelineState(&stream_desc)? };
        Ok(pso)
    }

    /// Hash PSO description for caching
    fn hash_pso_desc(&self, desc: &D3D12_GRAPHICS_PIPELINE_STATE_DESC) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        // Hash relevant fields (simplified)
        format!("{:?}", desc).hash(&mut hasher);
        hasher.finish()
    }

    fn hash_compute_pso_desc(&self, desc: &D3D12_COMPUTE_PIPELINE_STATE_DESC) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        format!("{:?}", desc).hash(&mut hasher);
        hasher.finish()
    }

    /// Get vertex shader bytecode (placeholder - would load from compiled .cso files)
    fn get_vertex_shader_bytecode(&self) -> CoreResult<Vec<u8>> {
        // In production, load from compiled shader files
        // For now, return minimal passthrough VS
        Ok(vec![
            // Minimal DXBC header placeholder
            0x44, 0x58, 0x42, 0x43, // "DXBC"
            0, 0, 0, 0, // checksum
            1, 0, 0, 0, // version
            0, 0, 0, 0, // size
        ])
    }

    /// Get pixel shader bytecode (placeholder)
    fn get_pixel_shader_bytecode(&self) -> CoreResult<Vec<u8>> {
        Ok(vec![
            0x44, 0x58, 0x42, 0x43,
            0, 0, 0, 0,
            1, 0, 0, 0,
            0, 0, 0, 0,
        ])
    }

    /// Load compute shader bytecode
    fn load_compute_shader(&self, name: &str) -> CoreResult<Vec<u8>> {
        let path = self.shader_cache_path.join(format!("{}.cso", name));
        if path.exists() {
            Ok(std::fs::read(path)?)
        } else {
            // Return placeholder
            Ok(vec![
                0x44, 0x58, 0x42, 0x43,
                0, 0, 0, 0,
                1, 0, 0, 0,
                0, 0, 0, 0,
            ])
        }
    }

    /// Save PSO cache to disk
    async fn save_pso_cache(&self) -> CoreResult<()> {
        let cache = self.pso_cache.lock().unwrap();
        let cache_path = self.shader_cache_path.join("pso_cache.bin");
        
        // In production, serialize PSO blob data
        // For now, just write a marker file
        std::fs::write(cache_path, format!("PSO Cache: {} entries", cache.len()))?;
        
        Ok(())
    }

    /// Load PSO cache from disk
    pub async fn load_pso_cache(&self) -> CoreResult<()> {
        let cache_path = self.shader_cache_path.join("pso_cache.bin");
        if cache_path.exists() {
            info!("Loading PSO cache from disk...");
            // Would deserialize and recreate PSOs
        }
        Ok(())
    }

    fn report_progress(&self, progress: f32, message: &str) {
        if let Some(tx) = &self.progress_tx {
            let _ = tx.try_send((progress, message.to_string()));
        }
    }

    /// Get cached PSO
    pub fn get_pso(&self, hash: u64) -> Option<ID3D12PipelineState> {
        self.pso_cache.lock().unwrap().get(&hash).map(|e| e.pso.clone())
    }
}

/// Warm-up statistics
#[derive(Debug, Default, Clone)]
pub struct WarmupStats {
    pub graphics_psos: u32,
    pub compute_psos: u32,
    pub rt_psos: u32,
    pub mesh_psos: u32,
    pub feedback_psos: u32,
    pub total_time_ms: u32,
}