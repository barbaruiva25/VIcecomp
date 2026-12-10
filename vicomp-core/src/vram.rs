//! VRAM Management for RTX 5060 8GB
//!
//! Implements heap allocation strategies:
//! - Permanent Resident Heap (~1.2 GB) for base mipmaps (64x64 to 512x512)
//! - Streaming Heap (dynamic) for high-res mipmaps (1024x1024, 2048x2048)
//! - Ring buffer descriptor pool for SRV management

use windows::{
    core::{Interface, Result as WindowsResult},
    Win32::Graphics::Direct3D12::*,
    Win32::Graphics::Dxgi::Common::*,
};
use crate::{CoreError, CoreResult, config::GraphicsConfig, device::D3D12Device};
use std::sync::{Arc, RwLock};
use parking_lot::Mutex;
use std::collections::HashMap;
use tracing::{info, warn, debug, trace};

/// VRAM Budget configuration
#[derive(Debug, Clone)]
pub struct VramBudget {
    pub total_physical_mb: u64,
    pub safe_budget_mb: u64,
    pub resident_heap_mb: u64,
    pub streaming_heap_mb: u64,
    pub system_reserved_mb: u64,
    pub current_usage_mb: u64,
    pub peak_usage_mb: u64,
}

impl VramBudget {
    pub fn new(total_physical_mb: u64, config: &GraphicsConfig) -> Self {
        let safe_budget = config.vram_budget_mb.min(total_physical_mb.saturating_sub(1024));
        let resident_heap_mb = 1200; // ~1.2 GB for base mips
        let streaming_heap_mb = safe_budget.saturating_sub(resident_heap_mb);
        
        Self {
            total_physical_mb,
            safe_budget_mb: safe_budget,
            resident_heap_mb,
            streaming_heap_mb,
            system_reserved_mb: 1024,
            current_usage_mb: 0,
            peak_usage_mb: 0,
        }
    }

    pub fn available_streaming_mb(&self) -> u64 {
        self.streaming_heap_mb.saturating_sub(self.current_usage_mb.saturating_sub(self.resident_heap_mb))
    }

    pub fn can_allocate(&self, size_mb: u64) -> bool {
        self.current_usage_mb + size_mb <= self.safe_budget_mb
    }
}

/// Heap allocation entry
#[derive(Debug, Clone)]
struct HeapAllocation {
    heap: ID3D12Heap,
    offset: u64,
    size: u64,
    resource_type: ResourceType,
    last_access_frame: u64,
    is_resident: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResourceType {
    ResidentMipmap,
    StreamingMipmap,
    ShaderCache,
    RenderTarget,
    DepthStencil,
    Buffer,
}

/// VRAM Manager with two-tier heap strategy
pub struct VramManager {
    device: Arc<D3D12Device>,
    budget: Arc<RwLock<VramBudget>>,
    resident_heap: Arc<Mutex<Option<ID3D12Heap>>>,
    streaming_heaps: Arc<Mutex<Vec<ID3D12Heap>>>,
    allocations: Arc<Mutex<HashMap<u64, HeapAllocation>>>,
    next_allocation_id: Arc<Mutex<u64>>,
    frame_counter: Arc<Mutex<u64>>,
    streaming_config: StreamingConfig,
}

#[derive(Debug, Clone)]
pub struct StreamingConfig {
    pub max_streaming_mips_per_frame: u32,
    pub eviction_threshold_mb: u64,
    pub prefetch_distance: f32,
    pub mip_bias: f32,
}

impl Default for StreamingConfig {
    fn default() -> Self {
        Self {
            max_streaming_mips_per_frame: 8,
            eviction_threshold_mb: 500,
            prefetch_distance: 1.5,
            mip_bias: 0.0,
        }
    }
}

impl VramManager {
    pub fn new(device: Arc<D3D12Device>, config: &GraphicsConfig) -> CoreResult<Self> {
        let physical_vram_mb = device.hardware_info.read().vram_physical_mb;
        let budget = VramBudget::new(physical_vram_mb, config);
        
        info!("VRAM Budget: {} MB safe, {} MB resident, {} MB streaming",
              budget.safe_budget_mb, budget.resident_heap_mb, budget.streaming_heap_mb);

        // Create permanent resident heap (~1.2 GB)
        let resident_heap_size = budget.resident_heap_mb * 1024 * 1024;
        let resident_heap = device.create_heap(
            resident_heap_size,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS | D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES,
        )?;
        info!("Created resident heap: {} MB", budget.resident_heap_mb);

        // Create initial streaming heap
        let streaming_heap_size = budget.streaming_heap_mb * 1024 * 1024;
        let streaming_heap = device.create_heap(
            streaming_heap_size,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS | D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES,
        )?;

        let mut streaming_heaps = Vec::new();
        streaming_heaps.push(streaming_heap);

        Ok(Self {
            device,
            budget: Arc::new(RwLock::new(budget)),
            resident_heap: Arc::new(Mutex::new(Some(resident_heap))),
            streaming_heaps: Arc::new(Mutex::new(streaming_heaps)),
            allocations: Arc::new(Mutex::new(HashMap::new())),
            next_allocation_id: Arc::new(Mutex::new(1)),
            frame_counter: Arc::new(Mutex::new(0)),
            streaming_config: StreamingConfig::default(),
        })
    }

    /// Allocate resource in resident heap (for base mipmaps 64x64 - 512x512)
    pub fn allocate_resident(
        &self,
        resource_desc: &D3D12_RESOURCE_DESC,
        initial_state: D3D12_RESOURCE_STATES,
        clear_value: Option<&D3D12_CLEAR_VALUE>,
    ) -> CoreResult<(ID3D12Resource, u64)> {
        let size = self.calculate_resource_size(resource_desc);
        let size_mb = size / (1024 * 1024);

        let mut budget = self.budget.write().map_err(|_| CoreError::VramBudgetExceeded { requested_mb: size_mb, available_mb: 0 })?;
        if !budget.can_allocate(size_mb) {
            drop(budget);
            self.evict_streaming_resources(size_mb)?;
            budget = self.budget.write().map_err(|_| CoreError::VramBudgetExceeded { requested_mb: size_mb, available_mb: 0 })?;
            if !budget.can_allocate(size_mb) {
                return Err(CoreError::VramBudgetExceeded {
                    requested_mb: size_mb,
                    available_mb: budget.safe_budget_mb.saturating_sub(budget.current_usage_mb),
                });
            }
        }

        let heap_guard = self.resident_heap.lock();
        let heap = heap_guard.as_ref().ok_or(CoreError::VramBudgetExceeded {
            requested_mb: size_mb,
            available_mb: 0,
        })?;

        let offset = self.find_free_offset_in_heap(heap, size)?;
        
        let resource = self.device.create_placed_resource(
            heap,
            offset,
            resource_desc,
            initial_state,
            clear_value,
        )?;

        let allocation_id = {
            let mut next_id = self.next_allocation_id.lock();
            let id = *next_id;
            *next_id += 1;
            id
        };

        let allocation = HeapAllocation {
            heap: heap.clone(),
            offset,
            size,
            resource_type: ResourceType::ResidentMipmap,
            last_access_frame: *self.frame_counter.lock(),
            is_resident: true,
        };

        self.allocations.lock().insert(allocation_id, allocation);
        budget.current_usage_mb += size_mb;
        budget.peak_usage_mb = budget.peak_usage_mb.max(budget.current_usage_mb);

        trace!("Allocated resident resource: {} MB at offset {}", size_mb, offset);

        Ok((resource, allocation_id))
    }

    /// Allocate resource in streaming heap (for high-res mipmaps 1024x1024+)
    pub fn allocate_streaming(
        &self,
        resource_desc: &D3D12_RESOURCE_DESC,
        initial_state: D3D12_RESOURCE_STATES,
        clear_value: Option<&D3D12_CLEAR_VALUE>,
    ) -> CoreResult<(ID3D12Resource, u64)> {
        let size = self.calculate_resource_size(resource_desc);
        let size_mb = size / (1024 * 1024);

        let mut budget = self.budget.write().map_err(|_| CoreError::VramBudgetExceeded { requested_mb: size_mb, available_mb: 0 })?;
        if !budget.can_allocate(size_mb) {
            drop(budget);
            self.evict_streaming_resources(size_mb)?;
            budget = self.budget.write().map_err(|_| CoreError::VramBudgetExceeded { requested_mb: size_mb, available_mb: 0 })?;
            if !budget.can_allocate(size_mb) {
                return Err(CoreError::VramBudgetExceeded {
                    requested_mb: size_mb,
                    available_mb: budget.safe_budget_mb.saturating_sub(budget.current_usage_mb),
                });
            }
        }

        // Find or create streaming heap with space
        let (heap, offset) = self.find_streaming_heap_space(size)?;

        let resource = self.device.create_placed_resource(
            &heap,
            offset,
            resource_desc,
            initial_state,
            clear_value,
        )?;

        let allocation_id = {
            let mut next_id = self.next_allocation_id.lock();
            let id = *next_id;
            *next_id += 1;
            id
        };

        let allocation = HeapAllocation {
            heap,
            offset,
            size,
            resource_type: ResourceType::StreamingMipmap,
            last_access_frame: *self.frame_counter.lock(),
            is_resident: false,
        };

        self.allocations.lock().insert(allocation_id, allocation);
        budget.current_usage_mb += size_mb;
        budget.peak_usage_mb = budget.peak_usage_mb.max(budget.current_usage_mb);

        trace!("Allocated streaming resource: {} MB", size_mb);

        Ok((resource, allocation_id))
    }

    /// Find free offset in heap using simple bump allocation with free list
    fn find_free_offset_in_heap(&self, heap: &ID3D12Heap, size: u64) -> CoreResult<u64> {
        let mut allocations = self.allocations.lock();
        let mut max_offset = 0u64;
        
        for alloc in allocations.values() {
            if alloc.heap == *heap {
                max_offset = max_offset.max(alloc.offset + alloc.size);
            }
        }

        // Align to 64KB
        let aligned_offset = (max_offset + 65535) & !65535;
        
        // Check heap size
        let heap_desc = unsafe { heap.GetDesc() };
        if aligned_offset + size > heap_desc.SizeInBytes {
            return Err(CoreError::VramBudgetExceeded {
                requested_mb: size / (1024 * 1024),
                available_mb: (heap_desc.SizeInBytes - aligned_offset) / (1024 * 1024),
            });
        }

        Ok(aligned_offset)
    }

    /// Find streaming heap with available space
    fn find_streaming_heap_space(&self, size: u64) -> CoreResult<(ID3D12Heap, u64)> {
        let heaps = self.streaming_heaps.lock();
        
        for heap in heaps.iter() {
            let heap_desc = unsafe { heap.GetDesc() };
            let mut max_offset = 0u64;
            
            let allocations = self.allocations.lock();
            for alloc in allocations.values() {
                if alloc.heap == *heap {
                    max_offset = max_offset.max(alloc.offset + alloc.size);
                }
            }
            
            let aligned_offset = (max_offset + 65535) & !65535;
            if aligned_offset + size <= heap_desc.SizeInBytes {
                return Ok((heap.clone(), aligned_offset));
            }
        }

        // Need new heap
        drop(heaps);
        let mut heaps = self.streaming_heaps.lock();
        
        let budget_guard = self.budget.read().map_err(|_| CoreError::VramBudgetExceeded { requested_mb: 0, available_mb: 0 })?;
        let new_heap_size = (budget_guard.streaming_heap_mb * 1024 * 1024).min(2048 * 1024 * 1024); // Max 2GB per heap
        drop(budget_guard);

        let new_heap = self.device.create_heap(
            new_heap_size,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS | D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES,
        )?;

        info!("Created new streaming heap: {} MB", new_heap_size / (1024 * 1024));
        heaps.push(new_heap.clone());
        Ok((new_heap, 0))
    }

    /// Evict least recently used streaming resources
    fn evict_streaming_resources(&self, needed_mb: u64) -> CoreResult<()> {
        let mut allocations = self.allocations.lock();
        let current_frame = *self.frame_counter.lock();
        
        // Collect streaming allocations sorted by last access
        let mut streaming_allocs: Vec<_> = allocations.iter()
            .filter(|(_, a)| a.resource_type == ResourceType::StreamingMipmap)
            .map(|(id, a)| (*id, a.last_access_frame, a.size))
            .collect();
        
        streaming_allocs.sort_by_key(|(_, frame, _)| *frame);

        let mut freed_mb = 0u64;
        for (id, _, size) in streaming_allocs {
            if freed_mb >= needed_mb {
                break;
            }
            if allocations.remove(&id).is_some() {
                freed_mb += size / (1024 * 1024);
                debug!("Evicted streaming resource: {} MB", size / (1024 * 1024));
            }
        }

        let mut budget = self.budget.write().map_err(|_| CoreError::VramBudgetExceeded { requested_mb: 0, available_mb: 0 })?;
        budget.current_usage_mb = budget.current_usage_mb.saturating_sub(freed_mb);

        info!("Evicted {} MB of streaming resources", freed_mb);
        Ok(())
    }

    /// Mark resource as accessed this frame
    pub fn touch_resource(&self, allocation_id: u64) {
        let mut allocations = self.allocations.lock();
        if let Some(alloc) = allocations.get_mut(&allocation_id) {
            alloc.last_access_frame = *self.frame_counter.lock();
        }
    }

    /// Advance frame counter
    pub fn next_frame(&self) {
        let mut frame = self.frame_counter.lock();
        *frame += 1;
        
        // Update VRAM usage from DXGI
        if let Err(e) = self.device.update_hardware_info() {
            warn!("Failed to update hardware info: {}", e);
        }
        
        if let Ok(mut budget) = self.budget.write() {
            budget.current_usage_mb = self.device.hardware_info.read().vram_current_usage_mb;
        }
    }

    /// Get current VRAM usage
    pub fn get_usage(&self) -> (u64, u64, u64) {
        if let Ok(budget) = self.budget.read() {
            (budget.current_usage_mb, budget.safe_budget_mb, budget.peak_usage_mb)
        } else {
            (0, 0, 0)
        }
    }

    /// Calculate resource size in bytes
    fn calculate_resource_size(&self, desc: &D3D12_RESOURCE_DESC) -> u64 {
        let width = desc.Width as u64;
        let height = desc.Height as u64;
        let depth = desc.DepthOrArraySize as u64;
        let mip_levels = desc.MipLevels as u64;
        let format_size = Self::format_size(desc.Format);
        
        // Simplified calculation - actual would use GetCopyableFootprints
        let mut total = 0u64;
        let mut w = width;
        let mut h = height;
        
        for _ in 0..mip_levels {
            let row_pitch = ((w * format_size + 255) / 256) * 256; // 256-byte aligned
            total += row_pitch * h * depth;
            w = (w / 2).max(1);
            h = (h / 2).max(1);
        }
        
        total
    }

    fn format_size(format: DXGI_FORMAT) -> u64 {
        match format {
            DXGI_FORMAT_R8G8B8A8_UNORM => 4,
            DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => 4,
            DXGI_FORMAT_BC1_UNORM => 8,
            DXGI_FORMAT_BC1_UNORM_SRGB => 8,
            DXGI_FORMAT_BC2_UNORM => 16,
            DXGI_FORMAT_BC2_UNORM_SRGB => 16,
            DXGI_FORMAT_BC3_UNORM => 16,
            DXGI_FORMAT_BC3_UNORM_SRGB => 16,
            DXGI_FORMAT_BC4_UNORM => 8,
            DXGI_FORMAT_BC5_UNORM => 16,
            DXGI_FORMAT_BC6H_UF16 => 16,
            DXGI_FORMAT_BC6H_SF16 => 16,
            DXGI_FORMAT_BC7_UNORM => 16,
            DXGI_FORMAT_BC7_UNORM_SRGB => 16,
            DXGI_FORMAT_R16G16B16A16_FLOAT => 8,
            DXGI_FORMAT_R32G32B32A32_FLOAT => 16,
            _ => 4,
        }
    }

    /// Get resident heap for direct access
    pub fn resident_heap(&self) -> Option<ID3D12Heap> {
        self.resident_heap.lock().clone()
    }

    /// Get streaming heaps
    pub fn streaming_heaps(&self) -> Vec<ID3D12Heap> {
        self.streaming_heaps.lock().clone()
    }

    /// Configure streaming parameters
    pub fn set_streaming_config(&mut self, config: StreamingConfig) {
        self.streaming_config = config;
    }
}