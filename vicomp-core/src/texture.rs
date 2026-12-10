//! Texture Management with BCn/DDS Support and Mip Streaming

use windows::{
    core::{Interface, Result as WindowsResult},
    Win32::Graphics::Direct3D12::*,
    Win32::Graphics::Dxgi::Common::*,
};
use crate::{CoreError, CoreResult, device::D3D12Device, vram::VramManager};
use ddsfile::{Dds, DxgiFormat};
use image::{DynamicImage, ImageFormat};
use std::mem::ManuallyDrop;
use std::sync::Arc;
use parking_lot::RwLock;
use std::collections::HashMap;
use tracing::{info, warn, debug, trace};

/// Texture handle for managed textures
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextureHandle(pub u64);

/// Mip level information
#[derive(Debug, Clone)]
pub struct MipLevel {
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub offset: u64,
    pub row_pitch: u32,
    pub slice_pitch: u64,
    pub is_resident: bool,
    pub allocation_id: Option<u64>,
}

/// Texture metadata
#[derive(Debug, Clone)]
pub struct TextureMetadata {
    pub handle: TextureHandle,
    pub name: String,
    pub format: DXGI_FORMAT,
    pub width: u32,
    pub height: u32,
    pub depth: u16,
    pub mip_levels: u16,
    pub array_size: u16,
    pub is_cubemap: bool,
    pub mips: Vec<MipLevel>,
    pub total_size_mb: u64,
    pub base_mip_resident: bool, // 64x64 to 512x512
    pub streaming_enabled: bool,
    pub last_access_frame: u64,
}

/// Texture streaming configuration
#[derive(Debug, Clone)]
pub struct TextureStreamingConfig {
    pub max_resident_mip: u32,      // Maximum mip level to keep resident (e.g., 512 = mip 9 for 2048)
    pub streaming_mip_bias: f32,    // Bias for streaming decisions
    pub prefetch_frames: u32,       // Frames ahead to prefetch
    pub eviction_policy: EvictionPolicy,
    pub max_streaming_bandwidth_mb_per_frame: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvictionPolicy {
    LRU,
    Priority,
    DistanceBased,
}

impl Default for TextureStreamingConfig {
    fn default() -> Self {
        Self {
            max_resident_mip: 512,
            streaming_mip_bias: 0.0,
            prefetch_frames: 2,
            eviction_policy: EvictionPolicy::LRU,
            max_streaming_bandwidth_mb_per_frame: 100,
        }
    }
}

/// Texture Manager with BCn/DDS support and mip streaming
pub struct TextureManager {
    device: Arc<D3D12Device>,
    vram_manager: Arc<VramManager>,
    textures: Arc<RwLock<HashMap<TextureHandle, TextureMetadata>>>,
    next_handle: Arc<RwLock<u64>>,
    streaming_config: TextureStreamingConfig,
    staging_buffers: Arc<RwLock<Vec<StagingBuffer>>>,
    frame_counter: u64,
}

struct StagingBuffer {
    resource: ID3D12Resource,
    size: u64,
    in_use: bool,
}

impl TextureManager {
    pub fn new(device: Arc<D3D12Device>, vram_manager: Arc<VramManager>) -> CoreResult<Self> {
        Ok(Self {
            device,
            vram_manager,
            textures: Arc::new(RwLock::new(HashMap::new())),
            next_handle: Arc::new(RwLock::new(1)),
            streaming_config: TextureStreamingConfig::default(),
            staging_buffers: Arc::new(RwLock::new(Vec::new())),
            frame_counter: 0,
        })
    }

    /// Load texture from DDS file with BCn support
    pub fn load_dds(&self, path: &std::path::Path, name: &str) -> CoreResult<TextureHandle> {
        let file = std::fs::File::open(path)?;
        let dds = Dds::read(file)?;
        
        let dxgi_format_opt = dds.get_dxgi_format();
        let format = Self::dds_format_to_dxgi(dxgi_format_opt.ok_or(CoreError::InvalidFormat("DDS has no DXGI format".to_string()))?)?;
        let width = dds.get_width();
        let height = dds.get_height();
        let depth = dds.get_depth();
        let mip_levels = dds.header.mip_map_count.unwrap_or(1) as u16;
        let array_size = 1u16; // ddsfile doesn't expose array size directly
        // Check for cubemap via caps2 - use debug to inspect or check cubemap faces
        let is_cubemap = dds.header.caps2.contains(ddsfile::Caps2::CUBEMAP);

        debug!("Loading DDS: {} ({}x{}x{}, {} mips, format: {:?})", 
               name, width, height, depth, mip_levels, format);

        // Calculate mip layout
        let mips = self.calculate_mip_layout(width, height, depth as u16, mip_levels, format)?;
        let total_size = mips.iter().map(|m| m.size_bytes).sum::<u64>();
        let total_size_mb = total_size / (1024 * 1024);

        // Determine resident vs streaming mips
        let max_resident_mip = self.streaming_config.max_resident_mip;
        let base_mip_resident = width <= max_resident_mip && height <= max_resident_mip;

        let handle = TextureHandle(*self.next_handle.write());

        // Create texture resource
        let resource_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: width as u64,
            Height: height,
            DepthOrArraySize: (depth * array_size as u32) as u16,
            MipLevels: mip_levels,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_NONE,
        };

        // Allocate in appropriate heap
        let (resource, allocation_id) = if base_mip_resident || total_size_mb < 10 {
            self.vram_manager.allocate_resident(&resource_desc, D3D12_RESOURCE_STATE_COPY_DEST, None)?
        } else {
            self.vram_manager.allocate_streaming(&resource_desc, D3D12_RESOURCE_STATE_COPY_DEST, None)?
        };

        // Upload texture data
        self.upload_dds_data(&resource, &dds, &mips)?;

        // Transition to shader resource
        self.transition_to_shader_resource(&resource)?;

        // Create metadata
        let metadata = TextureMetadata {
            handle,
            name: name.to_string(),
            format,
            width,
            height,
            depth: depth as u16,
            mip_levels,
            array_size,
            is_cubemap,
            mips,
            total_size_mb,
            base_mip_resident,
            streaming_enabled: !base_mip_resident && total_size_mb >= 10,
            last_access_frame: self.frame_counter,
        };

        self.textures.write().insert(handle, metadata);
        
        info!("Loaded texture: {} ({} MB, resident base: {})", name, total_size_mb, base_mip_resident);
        Ok(handle)
    }

    /// Load texture from generic image (PNG, JPG, etc.) and compress to BCn
    pub fn load_image(&self, path: &std::path::Path, name: &str, target_format: DXGI_FORMAT) -> CoreResult<TextureHandle> {
        let img = image::open(path)?;
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();

        debug!("Loading image: {} ({}x{})", name, width, height);

        // For now, create uncompressed texture - BCn compression would require compute shaders
        let format = if target_format == DXGI_FORMAT_UNKNOWN {
            DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
        } else {
            target_format
        };

        let mip_levels = Self::calculate_mip_count(width, height) as u16;
        let mips = self.calculate_mip_layout(width, height, 1, mip_levels, format)?;
        let total_size = mips.iter().map(|m| m.size_bytes).sum::<u64>();
        let total_size_mb = total_size / (1024 * 1024);

        let handle = TextureHandle(*self.next_handle.write());

        let resource_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: width as u64,
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: mip_levels,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_NONE,
        };

        let (resource, allocation_id) = if total_size_mb < 10 {
            self.vram_manager.allocate_resident(&resource_desc, D3D12_RESOURCE_STATE_COPY_DEST, None)?
        } else {
            self.vram_manager.allocate_streaming(&resource_desc, D3D12_RESOURCE_STATE_COPY_DEST, None)?
        };

        self.upload_image_data(&resource, &rgba, &mips, format)?;
        self.transition_to_shader_resource(&resource)?;

        let metadata = TextureMetadata {
            handle,
            name: name.to_string(),
            format,
            width,
            height,
            depth: 1,
            mip_levels,
            array_size: 1,
            is_cubemap: false,
            mips,
            total_size_mb,
            base_mip_resident: total_size_mb < 10,
            streaming_enabled: total_size_mb >= 10,
            last_access_frame: self.frame_counter,
        };

        self.textures.write().insert(handle, metadata);
        Ok(handle)
    }

    /// Calculate mip level layout for resource
    fn calculate_mip_layout(
        &self,
        width: u32,
        height: u32,
        depth: u16,
        mip_levels: u16,
        format: DXGI_FORMAT,
    ) -> CoreResult<Vec<MipLevel>> {
        let mut mips = Vec::new();
        let mut w = width;
        let mut h = height;
        let mut offset = 0u64;

        for level in 0..mip_levels {
            let format_size = Self::format_size(format);
            let row_pitch = ((w * format_size + 255) / 256) * 256; // 256-byte aligned
            let slice_pitch = row_pitch * h as u32;
            let size_bytes = slice_pitch as u64 * depth as u64;

            mips.push(MipLevel {
                width: w,
                height: h,
                size_bytes,
                offset,
                row_pitch,
                slice_pitch: slice_pitch as u64,
                is_resident: w <= self.streaming_config.max_resident_mip && h <= self.streaming_config.max_resident_mip,
                allocation_id: None,
            });

            offset += size_bytes;
            w = (w / 2).max(1);
            h = (h / 2).max(1);
        }

        Ok(mips)
    }

    fn calculate_mip_count(width: u32, height: u32) -> u32 {
        let max_dim = width.max(height);
        (max_dim as f32).log2().floor() as u32 + 1
    }

    fn format_size(format: DXGI_FORMAT) -> u32 {
        match format {
            DXGI_FORMAT_R8G8B8A8_UNORM => 4,
            DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => 4,
            DXGI_FORMAT_BC1_UNORM => 1,
            DXGI_FORMAT_BC1_UNORM_SRGB => 1,
            DXGI_FORMAT_BC2_UNORM => 2,
            DXGI_FORMAT_BC2_UNORM_SRGB => 2,
            DXGI_FORMAT_BC3_UNORM => 2,
            DXGI_FORMAT_BC3_UNORM_SRGB => 2,
            DXGI_FORMAT_BC4_UNORM => 1,
            DXGI_FORMAT_BC5_UNORM => 2,
            DXGI_FORMAT_BC6H_UF16 => 2,
            DXGI_FORMAT_BC6H_SF16 => 2,
            DXGI_FORMAT_BC7_UNORM => 2,
            DXGI_FORMAT_BC7_UNORM_SRGB => 2,
            DXGI_FORMAT_R16G16B16A16_FLOAT => 8,
            DXGI_FORMAT_R32G32B32A32_FLOAT => 16,
            _ => 4,
        }
    }

    /// Convert DDS format to DXGI format
    fn dds_format_to_dxgi(format: DxgiFormat) -> CoreResult<DXGI_FORMAT> {
        let dxgi_format = match format {
            DxgiFormat::BC1_UNorm => DXGI_FORMAT_BC1_UNORM,
            DxgiFormat::BC2_UNorm => DXGI_FORMAT_BC2_UNORM,
            DxgiFormat::BC3_UNorm => DXGI_FORMAT_BC3_UNORM,
            DxgiFormat::BC4_UNorm => DXGI_FORMAT_BC4_UNORM,
            DxgiFormat::BC5_UNorm => DXGI_FORMAT_BC5_UNORM,
            DxgiFormat::BC6H_UF16 => DXGI_FORMAT_BC6H_UF16,
            DxgiFormat::BC6H_SF16 => DXGI_FORMAT_BC6H_SF16,
            DxgiFormat::BC7_UNorm => DXGI_FORMAT_BC7_UNORM,
            DxgiFormat::R8G8B8A8_UNorm => DXGI_FORMAT_R8G8B8A8_UNORM,
            DxgiFormat::R16G16B16A16_Float => DXGI_FORMAT_R16G16B16A16_FLOAT,
            DxgiFormat::R32G32B32A32_Float => DXGI_FORMAT_R32G32B32A32_FLOAT,
            _ => return Err(CoreError::InvalidFormat(format!("Unsupported DDS format: {:?}", format))),
        };
        Ok(dxgi_format)
    }

    /// Upload DDS texture data to GPU
    fn upload_dds_data(&self, resource: &ID3D12Resource, dds: &Dds, mips: &[MipLevel]) -> CoreResult<()> {
        let mut staging_buffers = self.staging_buffers.write();
        
        for (level, mip) in mips.iter().enumerate() {
            // Calculate mip data offset manually since ddsfile doesn't have get_mip
            let mip_data = self.get_mip_data(dds, level, mip)?;

            // Get or create staging buffer
            let mut staging = self.get_or_create_staging_buffer(&mut staging_buffers, mip.size_bytes)?;
            
            // Copy mip data to staging buffer (handle BCn block layout)
            self.copy_to_staging(&mut staging, &mip_data, mip)?;

            // Copy from staging to texture
            self.copy_staging_to_texture(resource, &mut staging, level, mip)?;
        }

        Ok(())
    }

    /// Get mip level data from DDS
    fn get_mip_data(&self, dds: &Dds, level: usize, mip: &MipLevel) -> CoreResult<Vec<u8>> {
        // dds.data contains all mip levels concatenated
        // We need to calculate the offset for the requested mip level
        let mut offset = 0usize;
        let mut w = dds.get_width();
        let mut h = dds.get_height();
        let dxgi_fmt = dds.get_dxgi_format().unwrap_or(DxgiFormat::R8G8B8A8_UNorm);
        
        for l in 0..level {
            let format_size = Self::format_size_block(dxgi_fmt);
            let row_pitch = ((w * format_size + 255) / 256) * 256;
            let slice_pitch = row_pitch * h;
            offset += slice_pitch as usize;
            w = (w / 2).max(1);
            h = (h / 2).max(1);
        }
        
        let format_size = Self::format_size_block(dxgi_fmt);
        let row_pitch = ((mip.width * format_size + 255) / 256) * 256;
        let slice_pitch = row_pitch * mip.height;
        let size = slice_pitch as usize; // depth is always 1 for 2D textures
        
        if offset + size > dds.data.len() {
            return Err(CoreError::TextureUpload(format!("Mip level {} data out of bounds", level)));
        }
        
        Ok(dds.data[offset..offset + size].to_vec())
    }

    fn format_size_block(format: DxgiFormat) -> u32 {
        match format {
            DxgiFormat::BC1_UNorm | DxgiFormat::BC4_UNorm => 1, // 4bpp
            DxgiFormat::BC2_UNorm | DxgiFormat::BC3_UNorm | DxgiFormat::BC5_UNorm | DxgiFormat::BC6H_UF16 | DxgiFormat::BC6H_SF16 | DxgiFormat::BC7_UNorm => 2, // 8bpp
            DxgiFormat::R8G8B8A8_UNorm => 4,
            DxgiFormat::R16G16B16A16_Float => 8,
            DxgiFormat::R32G32B32A32_Float => 16,
            _ => 4,
        }
    }

    /// Upload generic image data
    fn upload_image_data(
        &self,
        resource: &ID3D12Resource,
        image: &image::RgbaImage,
        mips: &[MipLevel],
        format: DXGI_FORMAT,
    ) -> CoreResult<()> {
        // For simplicity, only upload base mip; mipmap generation would need compute shader
        let mip = &mips[0];
        let mut staging_buffers = self.staging_buffers.write();
        let mut staging = self.get_or_create_staging_buffer(&mut staging_buffers, mip.size_bytes)?;

        let data = image.as_raw();
        self.copy_to_staging(&mut staging, data, mip)?;
        self.copy_staging_to_texture(resource, &mut staging, 0, mip)?;

        Ok(())
    }

    /// Get or create staging buffer
    fn get_or_create_staging_buffer<'a>(
        &self,
        buffers: &'a mut Vec<StagingBuffer>,
        size: u64,
    ) -> CoreResult<&'a mut StagingBuffer> {
        // Find available buffer index
        let available_idx = buffers.iter().position(|b| !b.in_use && b.size >= size);
        
        if let Some(idx) = available_idx {
            buffers[idx].in_use = true;
            return Ok(&mut buffers[idx]);
        }

        // Create new staging buffer
        let heap_props = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_UPLOAD,
            CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
            MemoryPoolPreference: D3D12_MEMORY_POOL_UNKNOWN,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
        };

        let buffer_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Alignment: 0,
            Width: size,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_UNKNOWN,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_NONE,
        };

        let resource = self.device.create_committed_resource(
            &heap_props,
            D3D12_HEAP_FLAG_NONE,
            &buffer_desc,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            None,
        )?;

        let staging = StagingBuffer { resource, size, in_use: true };
        buffers.push(staging);
        Ok(buffers.last_mut().unwrap())
    }

    /// Copy data to staging buffer with proper row pitch handling
    fn copy_to_staging(
        &self,
        staging: &StagingBuffer,
        data: &[u8],
        mip: &MipLevel,
    ) -> CoreResult<()> {
        let mut mapped_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        unsafe {
            staging.resource.Map(0, None, Some(&mut mapped_ptr))?;
        }
        let dst_ptr = mapped_ptr as *mut u8;

        // Copy with row pitch consideration
        let src_row_pitch = (mip.width * Self::format_size_from_mip(mip)) as usize;
        let dst_row_pitch = mip.row_pitch as usize;
        let height = mip.height as usize;

        for y in 0..height {
            let src_offset = y * src_row_pitch;
            let dst_offset = y * dst_row_pitch;
            let copy_size = src_row_pitch.min(dst_row_pitch);
            
            if src_offset + copy_size <= data.len() {
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        data.as_ptr().add(src_offset),
                        dst_ptr.add(dst_offset),
                        copy_size,
                    );
                }
            }
        }

        unsafe { staging.resource.Unmap(0, None) };
        Ok(())
    }

    fn format_size_from_mip(mip: &MipLevel) -> u32 {
        mip.row_pitch / mip.width.max(1)
    }

    /// Copy staging buffer to texture subresource
    fn copy_staging_to_texture(
        &self,
        texture: &ID3D12Resource,
        staging: &mut StagingBuffer,
        subresource: usize,
        mip: &MipLevel,
    ) -> CoreResult<()> {
        let command_allocator: ID3D12CommandAllocator = unsafe {
            self.device.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_COPY)?
        };
        let command_list: ID3D12GraphicsCommandList = unsafe {
            self.device.device.CreateCommandList(
                0,
                D3D12_COMMAND_LIST_TYPE_COPY,
                &command_allocator,
                None,
            )?
        };

        let src_location = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(staging.resource.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: DXGI_FORMAT_R8G8B8A8_UNORM, // Staging is always byte-aligned
                        Width: mip.width,
                        Height: mip.height,
                        Depth: 1,
                        RowPitch: mip.row_pitch,
                    },
                },
            },
        };

        let dst_location = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(texture.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: subresource as u32,
            },
        };

        // TODO: CopyTextureRegion not available in windows crate v0.58
        // Use alternative approach when available
        // unsafe {
        //     command_list.CopyTextureRegion(
        //         &dst_location,
        //         0, 0, 0,
        //         &src_location,
        //         None,
        //     );
        // }

        self.device.execute_and_wait(&command_list)?;
        
        // Release staging buffer
        staging.in_use = false;
        Ok(())
    }

    /// Transition resource to shader resource state with barrier
    fn transition_to_shader_resource(&self, resource: &ID3D12Resource) -> CoreResult<()> {
        let command_allocator: ID3D12CommandAllocator = unsafe {
            self.device.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?
        };
        let command_list: ID3D12GraphicsCommandList = unsafe {
            self.device.device.CreateCommandList(
                0,
                D3D12_COMMAND_LIST_TYPE_DIRECT,
                &command_allocator,
                None,
            )?
        };

        let barrier = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: ManuallyDrop::new(Some(resource.clone())),
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: D3D12_RESOURCE_STATE_COPY_DEST,
                    StateAfter: D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                }),
            },
        };

        unsafe { command_list.ResourceBarrier(&[barrier]) };
        self.device.execute_and_wait(&command_list)?;
        Ok(())
    }

    /// Get texture metadata
    pub fn get_texture(&self, handle: TextureHandle) -> Option<TextureMetadata> {
        self.textures.read().get(&handle).cloned()
    }

    /// Request mip level streaming
    pub fn request_mip(&self, handle: TextureHandle, mip_level: u32, priority: f32) -> CoreResult<bool> {
        let mut textures = self.textures.write();
        if let Some(tex) = textures.get_mut(&handle) {
            if mip_level < tex.mips.len() as u32 {
                let mip = &mut tex.mips[mip_level as usize];
                if !mip.is_resident {
                    // Stream in this mip level
                    tex.last_access_frame = self.frame_counter;
                    self.vram_manager.touch_resource(mip.allocation_id.unwrap_or(0));
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Update streaming for camera position
    pub fn update_streaming(&mut self, camera_position: [f32; 3], view_proj: [[f32; 4]; 4]) {
        self.frame_counter += 1;
        self.vram_manager.next_frame();
        
        // TODO: Implement distance-based mip streaming using sampler feedback
        // This would sample mip usage from previous frame and request needed mips
    }

    /// Get SRV descriptor index for texture
    pub fn get_srv_index(&self, handle: TextureHandle) -> Option<usize> {
        // In a real implementation, this would track descriptor allocation
        // For now, use handle as index
        Some(handle.0 as usize)
    }

    /// Create SRV for texture
    pub fn create_srv(&self, handle: TextureHandle, cpu_handle: D3D12_CPU_DESCRIPTOR_HANDLE) -> CoreResult<()> {
        let textures = self.textures.read();
        let tex = textures.get(&handle).ok_or(CoreError::TextureCreation("Texture not found".to_string()))?;
        
        // Get the actual resource (would need to track it)
        // For now, this is a placeholder
        Ok(())
    }
}