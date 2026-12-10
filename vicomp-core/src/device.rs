//! D3D12 Device Management for NVIDIA RTX 5060

use windows::{
    core::{Interface, Result as WindowsResult, GUID},
    Win32::Foundation::{HWND, HANDLE, WAIT_OBJECT_0, CloseHandle},
    Win32::Graphics::Direct3D::*,
    Win32::Graphics::Direct3D12::*,
    Win32::Graphics::Dxgi::*,
    Win32::Graphics::Dxgi::Common::*,
    Win32::System::Com::*,
    Win32::System::LibraryLoader::*,
    Win32::System::Threading::{CreateEventExW, WaitForSingleObject, CREATE_EVENT},
    Win32::System::Memory::*,
};
use crate::{CoreError, CoreResult, config::HardwareInfo};
use std::sync::Arc;
use parking_lot::RwLock;
use tracing::{info, warn, debug};

/// D3D12 Device wrapper with NVIDIA RTX optimizations
pub struct D3D12Device {
    pub device: ID3D12Device8,
    pub adapter: IDXGIAdapter3,
    pub factory: IDXGIFactory6,
    pub hardware_info: Arc<RwLock<HardwareInfo>>,
    pub command_queue: ID3D12CommandQueue,
    pub copy_queue: ID3D12CommandQueue,
    pub compute_queue: ID3D12CommandQueue,
    pub fence: ID3D12Fence,
    pub fence_value: Arc<RwLock<u64>>,
    pub descriptor_heaps: DescriptorHeaps,
    pub frame_count: u32,
}

struct DescriptorHeaps {
    pub cbv_srv_uav: ID3D12DescriptorHeap,
    pub sampler: ID3D12DescriptorHeap,
    pub rtv: ID3D12DescriptorHeap,
    pub dsv: ID3D12DescriptorHeap,
}

impl D3D12Device {
    /// Create D3D12 device targeting NVIDIA RTX adapter
    pub fn new(headless: bool) -> CoreResult<Self> {
        info!("Initializing D3D12 device for NVIDIA RTX...");

        // Create DXGI Factory
        let factory: IDXGIFactory6 = unsafe {
            CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?
        };

        // Enumerate adapters and find NVIDIA RTX
        let adapter = Self::select_nvidia_rtx_adapter(&factory)?;
        let hardware_info = Self::query_hardware_info(&adapter)?;

        info!("Selected GPU: {}", hardware_info.gpu_name);
        info!("VRAM: {} MB physical, {} MB budget", 
              hardware_info.vram_physical_mb, hardware_info.vram_budget_mb);

        // Create D3D12 Device
        let device: ID3D12Device8 = unsafe {
            let mut device: Option<ID3D12Device8> = None;
            D3D12CreateDevice(
                &adapter,
                D3D_FEATURE_LEVEL_12_2,
                &mut device as *mut _ as *mut _,
            )?;
            device.ok_or(CoreError::DeviceCreation("D3D12CreateDevice returned null".to_string()))?
        };

        // Check feature support
        Self::check_feature_support(&device)?;

        // Create command queues
        let command_queue = Self::create_command_queue(&device, D3D12_COMMAND_LIST_TYPE_DIRECT)?;
        let copy_queue = Self::create_command_queue(&device, D3D12_COMMAND_LIST_TYPE_COPY)?;
        let compute_queue = Self::create_command_queue(&device, D3D12_COMMAND_LIST_TYPE_COMPUTE)?;

        // Create fence for synchronization
        let fence: ID3D12Fence = unsafe {
            device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?
        };

        // Create descriptor heaps
        let descriptor_heaps = Self::create_descriptor_heaps(&device)?;

        Ok(Self {
            device,
            adapter,
            factory,
            hardware_info: Arc::new(RwLock::new(hardware_info)),
            command_queue,
            copy_queue,
            compute_queue,
            fence,
            fence_value: Arc::new(RwLock::new(1)),
            descriptor_heaps,
            frame_count: 0,
        })
    }

    /// Get base ID3D12Device interface for methods not on ID3D12Device8
    fn base_device(&self) -> &ID3D12Device {
        // ID3D12Device8 implements ID3D12Device, so we can cast
        unsafe { std::mem::transmute::<&ID3D12Device8, &ID3D12Device>(&self.device) }
    }

    /// Select NVIDIA RTX adapter (prefer RTX 5060)
    fn select_nvidia_rtx_adapter(factory: &IDXGIFactory6) -> CoreResult<IDXGIAdapter3> {
        let mut best_adapter: Option<IDXGIAdapter3> = None;
        let mut best_score = 0;

        for i in 0.. {
            let adapter_result: WindowsResult<IDXGIAdapter1> = unsafe {
                factory.EnumAdapters1(i)
            };
            let adapter = match adapter_result {
                Ok(a) => a,
                Err(e) if e.code() == DXGI_ERROR_NOT_FOUND.into() => break,
                Err(e) => return Err(CoreError::AdapterEnumeration(e.to_string())),
            };

            let adapter3: IDXGIAdapter3 = adapter.cast()?;
            
            let desc = unsafe { adapter3.GetDesc()? };
            let vendor_id = desc.VendorId;
            let device_id = desc.DeviceId;
            let name = Self::wide_to_string(&desc.Description);

            // NVIDIA vendor ID = 0x10DE
            if vendor_id == 0x10DE {
                let mut score = 1000; // Base score for NVIDIA
                
                // RTX 5000 series (Blackwell) - device IDs 0x2???
                if device_id >= 0x2000 && device_id < 0x3000 {
                    score += 500;
                    if name.to_lowercase().contains("5060") {
                        score += 1000; // Prefer RTX 5060
                    }
                }
                // RTX 4000 series (Ada)
                else if device_id >= 0x1000 && device_id < 0x2000 {
                    score += 300;
                }
                // RTX 3000 series (Ampere)
                else if device_id >= 0x2000 && device_id < 0x3000 {
                    score += 200;
                }

                // Check for dedicated VRAM
                let mut vram_info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                unsafe { adapter3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut vram_info)? };
                if vram_info.Budget > 0 {
                    score += (vram_info.Budget / (1024 * 1024 * 1024)) as i32 * 10; // Bonus per GB
                }

                debug!("Found NVIDIA GPU: {} (VID: {:04X}, DID: {:04X}, Score: {})", 
                       name, vendor_id, device_id, score);

                if score > best_score {
                    best_score = score;
                    best_adapter = Some(adapter3);
                }
            }
        }

        best_adapter.ok_or(CoreError::NoSuitableAdapter)
    }

    /// Query hardware information via DXGI
    fn query_hardware_info(adapter: &IDXGIAdapter3) -> CoreResult<HardwareInfo> {
        let desc = unsafe { adapter.GetDesc()? };
        let name = Self::wide_to_string(&desc.Description);
        let vendor_id = desc.VendorId;
        let device_id = desc.DeviceId;

        // Query VRAM info using QueryVideoMemoryInfo
        let mut local_info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        let mut non_local_info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        unsafe { adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut local_info)? };
        unsafe { adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, &mut non_local_info)? };

        let vram_physical_mb = local_info.Budget / (1024 * 1024);
        let vram_current_usage_mb = local_info.CurrentUsage / (1024 * 1024);
        let shared_memory_mb = non_local_info.Budget / (1024 * 1024);

        // Safe budget: leave 1GB headroom for system/OS
        let vram_budget_mb = if vram_physical_mb > 1024 {
            vram_physical_mb.saturating_sub(1024)
        } else {
            vram_physical_mb * 85 / 100
        };

        // Check if RTX 5060 specifically
        let is_rtx_5060 = name.to_lowercase().contains("5060") || 
                          (vendor_id == 0x10DE && device_id >= 0x2000 && device_id < 0x2100);

        Ok(crate::config::HardwareInfo {
            gpu_name: name,
            gpu_vendor_id: vendor_id,
            gpu_device_id: device_id,
            vram_physical_mb,
            vram_current_usage_mb,
            vram_budget_mb,
            shared_system_memory_mb: shared_memory_mb,
            driver_version: format!("{}.{}.{}.{}", 
                (desc.Description[0] as u16) & 0xFFFF,
                (desc.Description[1] as u16) & 0xFFFF,
                (desc.Description[2] as u16) & 0xFFFF,
                (desc.Description[3] as u16) & 0xFFFF),
            is_nvidia_rtx: vendor_id == 0x10DE && device_id >= 0x1000,
            is_rtx_5060,
        })
    }

    /// Check D3D12 feature support
    fn check_feature_support(device: &ID3D12Device8) -> CoreResult<()> {
        // Check shader model 6.6+
        let mut feature_data = D3D12_FEATURE_DATA_D3D12_OPTIONS7::default();
        let hr = unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS7,
                &mut feature_data as *mut _ as *mut _,
                std::mem::size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS7>() as u32,
            )
        };
        if hr.is_ok() && feature_data.MeshShaderTier != D3D12_MESH_SHADER_TIER_NOT_SUPPORTED {
            info!("Mesh shaders supported");
        }

        // Check sampler feedback (D3D12_OPTIONS5 doesn't have SamplerFeedbackTier in this version)
        let mut feedback_data = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
        let hr = unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS5,
                &mut feedback_data as *mut _ as *mut _,
                std::mem::size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS5>() as u32,
            )
        };
        if hr.is_ok() && feedback_data.SRVOnlyTiledResourceTier3.as_bool() != false {
            info!("Sampler feedback / tiled resources tier 3 supported");
        }

        // Check variable rate shading
        let mut vrs_data = D3D12_FEATURE_DATA_D3D12_OPTIONS6::default();
        let hr = unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS6,
                &mut vrs_data as *mut _ as *mut _,
                std::mem::size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS6>() as u32,
            )
        };
        if hr.is_ok() && vrs_data.VariableShadingRateTier != D3D12_VARIABLE_SHADING_RATE_TIER_NOT_SUPPORTED {
            info!("Variable rate shading supported");
        }

        Ok(())
    }

    /// Create command queue
    fn create_command_queue(
        device: &ID3D12Device8,
        queue_type: D3D12_COMMAND_LIST_TYPE,
    ) -> CoreResult<ID3D12CommandQueue> {
        let queue_desc = D3D12_COMMAND_QUEUE_DESC {
            Type: queue_type,
            Priority: 0, // D3D12_COMMAND_QUEUE_PRIORITY_NORMAL = 0
            Flags: D3D12_COMMAND_QUEUE_FLAG_NONE,
            NodeMask: 0,
        };
        unsafe { device.CreateCommandQueue(&queue_desc) }.map_err(|e| CoreError::CommandQueueCreation(e.to_string()))
    }

    /// Create descriptor heaps
    fn create_descriptor_heaps(device: &ID3D12Device8) -> CoreResult<DescriptorHeaps> {
        // CBV/SRV/UAV heap - large for texture streaming
        let cbv_srv_uav_desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 1_000_000, // 1M descriptors for massive texture streaming
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        let cbv_srv_uav = unsafe { device.CreateDescriptorHeap(&cbv_srv_uav_desc)? };

        // Sampler heap
        let sampler_desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER,
            NumDescriptors: 2048,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        let sampler = unsafe { device.CreateDescriptorHeap(&sampler_desc)? };

        // RTV heap
        let rtv_desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            NumDescriptors: 1024,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
            NodeMask: 0,
        };
        let rtv = unsafe { device.CreateDescriptorHeap(&rtv_desc)? };

        // DSV heap
        let dsv_desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
            NumDescriptors: 1024,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
            NodeMask: 0,
        };
        let dsv = unsafe { device.CreateDescriptorHeap(&dsv_desc)? };

        Ok(DescriptorHeaps {
            cbv_srv_uav,
            sampler,
            rtv,
            dsv,
        })
    }

    /// Get next fence value and signal
    pub fn signal_fence(&self, queue: &ID3D12CommandQueue) -> CoreResult<u64> {
        let mut value = self.fence_value.write();
        *value += 1;
        let fence_value = *value;
        unsafe { queue.Signal(&self.fence, fence_value)? };
        Ok(fence_value)
    }

    /// Wait for fence value
    pub fn wait_for_fence(&self, fence_value: u64, timeout_ms: u32) -> CoreResult<()> {
        if unsafe { self.fence.GetCompletedValue() } < fence_value {
            let event = unsafe { CreateEventExW(None, None, CREATE_EVENT(0), 0x1F0003)? }; // EVENT_ALL_ACCESS
            unsafe { self.fence.SetEventOnCompletion(fence_value, event)? };
            let result = unsafe { WaitForSingleObject(event, timeout_ms) };
            unsafe { CloseHandle(event) };
            if result != WAIT_OBJECT_0 {
                return Err(CoreError::FenceCreation("Fence wait timeout".to_string()));
            }
        }
        Ok(())
    }

    /// Execute command list and wait
    pub fn execute_and_wait(&self, command_list: &ID3D12GraphicsCommandList) -> CoreResult<()> {
        unsafe { command_list.Close()? };
        let lists: [Option<ID3D12CommandList>; 1] = [Some(command_list.clone().into())];
        unsafe { self.command_queue.ExecuteCommandLists(&lists) };
        let fence_value = self.signal_fence(&self.command_queue)?;
        self.wait_for_fence(fence_value, 5000)?;
        Ok(())
    }

    /// Convert wide string to String
    fn wide_to_string(wide: &[u16; 128]) -> String {
        let len = wide.iter().position(|&c| c == 0).unwrap_or(128);
        String::from_utf16_lossy(&wide[..len])
    }

    /// Create placed resource on specific heap
    pub fn create_placed_resource(
        &self,
        heap: &ID3D12Heap,
        heap_offset: u64,
        resource_desc: &D3D12_RESOURCE_DESC,
        initial_state: D3D12_RESOURCE_STATES,
        clear_value: Option<&D3D12_CLEAR_VALUE>,
    ) -> CoreResult<ID3D12Resource> {
        let mut resource: Option<ID3D12Resource> = None;
        let clear_value_ptr = clear_value.map(|cv| cv as *const _);
        unsafe {
            self.base_device().CreatePlacedResource(
                heap,
                heap_offset,
                resource_desc,
                initial_state,
                clear_value_ptr,
                &mut resource as *mut _ as *mut _,
            )?
        };
        resource.ok_or(CoreError::TextureCreation("CreatePlacedResource returned null".to_string()))
    }

    /// Create committed resource
    pub fn create_committed_resource(
        &self,
        heap_properties: &D3D12_HEAP_PROPERTIES,
        heap_flags: D3D12_HEAP_FLAGS,
        resource_desc: &D3D12_RESOURCE_DESC,
        initial_state: D3D12_RESOURCE_STATES,
        clear_value: Option<&D3D12_CLEAR_VALUE>,
    ) -> CoreResult<ID3D12Resource> {
        let mut resource: Option<ID3D12Resource> = None;
        let clear_value_ptr = clear_value.map(|cv| cv as *const _);
        unsafe {
            self.base_device().CreateCommittedResource(
                heap_properties,
                heap_flags,
                resource_desc,
                initial_state,
                clear_value_ptr,
                &mut resource as *mut _ as *mut _,
            )?
        };
        resource.ok_or(CoreError::TextureCreation("CreateCommittedResource returned null".to_string()))
    }

    /// Create heap
    pub fn create_heap(
        &self,
        size_in_bytes: u64,
        heap_type: D3D12_HEAP_TYPE,
        flags: D3D12_HEAP_FLAGS,
    ) -> CoreResult<ID3D12Heap> {
        let heap_desc = D3D12_HEAP_DESC {
            SizeInBytes: size_in_bytes,
            Properties: D3D12_HEAP_PROPERTIES {
                Type: heap_type,
                CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
                MemoryPoolPreference: D3D12_MEMORY_POOL_UNKNOWN,
                CreationNodeMask: 1,
                VisibleNodeMask: 1,
            },
            Alignment: D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT as u64,
            Flags: flags,
        };
        let mut heap: Option<ID3D12Heap> = None;
        unsafe { self.base_device().CreateHeap(&heap_desc, &mut heap as *mut _ as *mut _)? };
        heap.ok_or(CoreError::TextureCreation("CreateHeap returned null".to_string()))
    }

    /// Get descriptor handle CPU
    pub fn get_cpu_descriptor_handle(&self, heap_type: D3D12_DESCRIPTOR_HEAP_TYPE, index: usize) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        let heap = match heap_type {
            D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV => &self.descriptor_heaps.cbv_srv_uav,
            D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER => &self.descriptor_heaps.sampler,
            D3D12_DESCRIPTOR_HEAP_TYPE_RTV => &self.descriptor_heaps.rtv,
            D3D12_DESCRIPTOR_HEAP_TYPE_DSV => &self.descriptor_heaps.dsv,
            _ => &self.descriptor_heaps.cbv_srv_uav,
        };
        let increment = unsafe { self.device.GetDescriptorHandleIncrementSize(heap_type) };
        let mut handle = unsafe { heap.GetCPUDescriptorHandleForHeapStart() };
        handle.ptr = handle.ptr.wrapping_add(index * increment as usize);
        handle
    }

    /// Get descriptor handle GPU
    pub fn get_gpu_descriptor_handle(&self, heap_type: D3D12_DESCRIPTOR_HEAP_TYPE, index: usize) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        let heap = match heap_type {
            D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV => &self.descriptor_heaps.cbv_srv_uav,
            D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER => &self.descriptor_heaps.sampler,
            _ => &self.descriptor_heaps.cbv_srv_uav,
        };
        let increment = unsafe { self.device.GetDescriptorHandleIncrementSize(heap_type) };
        let mut handle = unsafe { heap.GetGPUDescriptorHandleForHeapStart() };
        handle.ptr += (index as u64 * increment as u64);
        handle
    }

    /// Create shader resource view
    pub fn create_shader_resource_view(
        &self,
        resource: &ID3D12Resource,
        desc: Option<&D3D12_SHADER_RESOURCE_VIEW_DESC>,
        cpu_handle: D3D12_CPU_DESCRIPTOR_HANDLE,
    ) {
        let desc_ptr = desc.map(|d| d as *const _);
        unsafe { self.base_device().CreateShaderResourceView(resource, desc_ptr, cpu_handle) };
    }

    /// Create unordered access view
    pub fn create_unordered_access_view(
        &self,
        resource: &ID3D12Resource,
        counter_resource: Option<&ID3D12Resource>,
        desc: Option<&D3D12_UNORDERED_ACCESS_VIEW_DESC>,
        cpu_handle: D3D12_CPU_DESCRIPTOR_HANDLE,
    ) {
        let desc_ptr = desc.map(|d| d as *const _);
        unsafe { self.base_device().CreateUnorderedAccessView(resource, counter_resource, desc_ptr, cpu_handle) };
    }

    /// Create constant buffer view
    pub fn create_constant_buffer_view(
        &self,
        desc: &D3D12_CONSTANT_BUFFER_VIEW_DESC,
        cpu_handle: D3D12_CPU_DESCRIPTOR_HANDLE,
    ) {
        unsafe { self.base_device().CreateConstantBufferView(Some(desc), cpu_handle) };
    }

    /// Create sampler
    pub fn create_sampler(&self, desc: &D3D12_SAMPLER_DESC, cpu_handle: D3D12_CPU_DESCRIPTOR_HANDLE) {
        unsafe { self.base_device().CreateSampler(desc, cpu_handle) };
    }

    /// Get copyable footprint for texture upload
    pub fn get_copyable_footprints(
        &self,
        resource_desc: &D3D12_RESOURCE_DESC,
        first_subresource: u32,
        num_subresources: u32,
        base_offset: u64,
        layouts: &mut [D3D12_PLACED_SUBRESOURCE_FOOTPRINT],
        num_rows: &mut [u32],
        row_size_in_bytes: &mut [u64],
        total_bytes: &mut u64,
    ) {
        unsafe {
            self.base_device().GetCopyableFootprints(
                resource_desc,
                first_subresource,
                num_subresources,
                base_offset,
                Some(layouts.as_mut_ptr()),
                Some(num_rows.as_mut_ptr()),
                Some(row_size_in_bytes.as_mut_ptr()),
                Some(total_bytes),
            )
        };
    }

    /// Update hardware info (VRAM usage)
    pub fn update_hardware_info(&self) -> CoreResult<()> {
        let mut local_info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        unsafe { self.adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut local_info)? };
        let mut hw_info = self.hardware_info.write();
        hw_info.vram_current_usage_mb = local_info.CurrentUsage / (1024 * 1024);
        hw_info.vram_budget_mb = local_info.Budget / (1024 * 1024);
        Ok(())
    }
}