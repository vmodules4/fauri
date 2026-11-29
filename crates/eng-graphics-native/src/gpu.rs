//! The Vulkan device wgpu created, used directly: buffers and images of the native renderer,
//! their memory, and freeing them once the GPU is surely done with them.

use ash::vk;
use bevy::render::renderer::RenderDevice;
use gpu_allocator::MemoryLocation;
use gpu_allocator::vulkan::{Allocation, AllocationCreateDesc, AllocationScheme, Allocator, AllocatorCreateDesc};

/// Frames a resource is kept after it is released (more than any target has in flight).
const FRAMES_IN_FLIGHT: u64 = 4;

pub struct Buffer {
    pub raw: vk::Buffer,
    pub size: u64,
    allocation: Allocation,
}

impl Buffer {
    pub fn mapped(&mut self) -> &mut [u8] {
        self.allocation.mapped_slice_mut().expect("buffer is host visible")
    }
}

pub struct GpuImage {
    pub raw: vk::Image,
    pub view: vk::ImageView,
    memory: ImageMemory,
}

enum ImageMemory {
    Allocated(Allocation),
    /// Lazily allocated (tile memory): owned directly.
    Transient(vk::DeviceMemory),
}

enum Garbage {
    Buffer(Buffer),
    Image(GpuImage),
}

pub struct Gpu {
    pub device: ash::Device,
    pub allocator: Allocator,
    memory: vk::PhysicalDeviceMemoryProperties,
    frame: u64,
    garbage: Vec<(u64, Garbage)>,
}

impl Gpu {
    /// # Safety
    /// `render_device` must be a Vulkan device; the handles are used while it lives.
    pub unsafe fn new(render_device: &RenderDevice) -> Self {
        let hal = unsafe { render_device.wgpu_device().as_hal::<wgpu::hal::api::Vulkan>() }.expect("Vulkan device");
        let device = hal.raw_device().clone();
        let instance = hal.shared_instance().raw_instance().clone();
        let physical = hal.raw_physical_device();
        let memory = unsafe { instance.get_physical_device_memory_properties(physical) };
        let allocator = Allocator::new(&AllocatorCreateDesc {
            instance: instance.clone(),
            device: device.clone(),
            physical_device: physical,
            debug_settings: Default::default(),
            buffer_device_address: false,
            // The defaults (256 MB / 64 MB blocks) reserved twice what the assets of
            // the game this was tuned on use.
            allocation_sizes: gpu_allocator::AllocationSizes::new(32 << 20, 16 << 20),
        })
        .expect("GPU allocator");
        Self { device, allocator, memory, frame: 0, garbage: Vec::new() }
    }

    pub fn buffer(&mut self, size: u64, usage: vk::BufferUsageFlags, location: MemoryLocation, name: &str) -> Buffer {
        let info = vk::BufferCreateInfo::default().size(size.max(4)).usage(usage);
        unsafe {
            let raw = self.device.create_buffer(&info, None).expect("buffer");
            let requirements = self.device.get_buffer_memory_requirements(raw);
            let allocation = self.allocate(name, requirements, location, true);
            self.device.bind_buffer_memory(raw, allocation.memory(), allocation.offset()).expect("bind buffer");
            Buffer { raw, size: size.max(4), allocation }
        }
    }

    /// A sampled or attachment image in device memory, with a view of `view_type`.
    pub fn image(&mut self, info: &vk::ImageCreateInfo, view_type: vk::ImageViewType, aspect: vk::ImageAspectFlags, name: &str) -> GpuImage {
        unsafe {
            let raw = self.device.create_image(info, None).expect("image");
            let requirements = self.device.get_image_memory_requirements(raw);
            let allocation = self.allocate(name, requirements, MemoryLocation::GpuOnly, false);
            self.device.bind_image_memory(raw, allocation.memory(), allocation.offset()).expect("bind image");
            let view = self.view(raw, info, view_type, aspect);
            GpuImage { raw, view, memory: ImageMemory::Allocated(allocation) }
        }
    }

    /// An attachment that only ever lives in tile memory (MSAA colour, depth): lazily allocated,
    /// so on a tiled GPU it takes no memory and no bandwidth.
    pub fn transient_image(&mut self, info: &vk::ImageCreateInfo, aspect: vk::ImageAspectFlags) -> GpuImage {
        unsafe {
            let raw = self.device.create_image(info, None).expect("transient image");
            let requirements = self.device.get_image_memory_requirements(raw);
            let lazy = self.memory_type(requirements.memory_type_bits, vk::MemoryPropertyFlags::LAZILY_ALLOCATED);
            let index = lazy
                .or_else(|| self.memory_type(requirements.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL))
                .expect("memory type for an attachment");
            let memory = self
                .device
                .allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(requirements.size).memory_type_index(index), None)
                .expect("attachment memory");
            self.device.bind_image_memory(raw, memory, 0).expect("bind attachment");
            let view = self.view(raw, info, vk::ImageViewType::TYPE_2D_ARRAY, aspect);
            GpuImage { raw, view, memory: ImageMemory::Transient(memory) }
        }
    }

    /// A view of `image` (made from `info`).
    ///
    /// # Safety
    /// `image` is an image of this device, compatible with `info`.
    pub unsafe fn view(&self, image: vk::Image, info: &vk::ImageCreateInfo, view_type: vk::ImageViewType, aspect: vk::ImageAspectFlags) -> vk::ImageView {
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(aspect)
            .level_count(info.mip_levels)
            .layer_count(info.array_layers);
        let view = vk::ImageViewCreateInfo::default().image(image).view_type(view_type).format(info.format).subresource_range(range);
        unsafe { self.device.create_image_view(&view, None).expect("image view") }
    }

    fn memory_type(&self, bits: u32, flags: vk::MemoryPropertyFlags) -> Option<u32> {
        (0..self.memory.memory_type_count)
            .find(|&i| bits & (1 << i) != 0 && self.memory.memory_types[i as usize].property_flags.contains(flags))
    }

    fn allocate(&mut self, name: &str, requirements: vk::MemoryRequirements, location: MemoryLocation, linear: bool) -> Allocation {
        let desc = AllocationCreateDesc { name, requirements, location, linear, allocation_scheme: AllocationScheme::GpuAllocatorManaged };
        self.allocator.allocate(&desc).expect("GPU memory")
    }

    pub fn free_buffer(&mut self, buffer: Buffer) {
        self.garbage.push((self.frame, Garbage::Buffer(buffer)));
    }

    pub fn free_image(&mut self, image: GpuImage) {
        self.garbage.push((self.frame, Garbage::Image(image)));
    }

    /// Call once per frame: frees what the GPU can no longer be using.
    pub fn end_frame(&mut self) {
        self.frame += 1;
        let frame = self.frame;
        let (old, keep): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.garbage).into_iter().partition(|(at, _)| frame - at > FRAMES_IN_FLIGHT);
        self.garbage = keep;
        for (_, garbage) in old {
            unsafe {
                match garbage {
                    Garbage::Buffer(buffer) => {
                        self.device.destroy_buffer(buffer.raw, None);
                        let _ = self.allocator.free(buffer.allocation);
                    }
                    Garbage::Image(image) => {
                        self.device.destroy_image_view(image.view, None);
                        self.device.destroy_image(image.raw, None);
                        match image.memory {
                            ImageMemory::Allocated(allocation) => {
                                let _ = self.allocator.free(allocation);
                            }
                            ImageMemory::Transient(memory) => self.device.free_memory(memory, None),
                        }
                    }
                }
            }
        }
    }
}

/// The descriptor set of the frame's uniform buffer.
pub fn frame_set(gpu: &Gpu, layout: vk::DescriptorSetLayout, ubo: vk::Buffer) -> vk::DescriptorSet {
    unsafe {
        let sizes = [vk::DescriptorPoolSize { ty: vk::DescriptorType::UNIFORM_BUFFER, descriptor_count: 1 }];
        let pool = gpu.device.create_descriptor_pool(&vk::DescriptorPoolCreateInfo::default().max_sets(1).pool_sizes(&sizes), None).expect("frame pool");
        let layouts = [layout];
        let set = gpu.device.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts)).expect("frame set")[0];
        let buffer = [vk::DescriptorBufferInfo::default().buffer(ubo).range(vk::WHOLE_SIZE)];
        let write = vk::WriteDescriptorSet::default().dst_set(set).dst_binding(0).descriptor_type(vk::DescriptorType::UNIFORM_BUFFER).buffer_info(&buffer);
        gpu.device.update_descriptor_sets(&[write], &[]);
        set
    }
}
