//! Encoding a frame's passes into one command buffer, and reading targets back.

use super::*;

impl Engine {
    pub(crate) fn create_uniform_buffer(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("openvj uniforms"),
            size,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Render passes the last [`Engine::render`] encoded.
    pub fn last_pass_count(&self) -> usize {
        self.last_passes
    }

    pub(crate) fn submit(&mut self, passes: Vec<Pass>) {
        self.last_passes = passes.len();
        self.pool.end_frame();
        let needed = passes.len() as u64;
        if needed > self.uniform_slots {
            self.uniform_slots = needed.next_power_of_two();
            self.uniform_buf = Self::create_uniform_buffer(&self.gpu.device, self.uniform_slots * UNIFORM_STRIDE);
        }
        let mut data = vec![0u8; (needed * UNIFORM_STRIDE) as usize];
        for (i, p) in passes.iter().enumerate() {
            let off = i * UNIFORM_STRIDE as usize;
            data[off..off + size_of::<Uniforms>()].copy_from_slice(bytemuck::bytes_of(&p.uniforms));
        }
        if !data.is_empty() {
            self.gpu.queue.write_buffer(&self.uniform_buf, 0, &data);
        }

        // Effect uniform blocks, each at a 256-byte aligned offset.
        let mut fx_data = Vec::new();
        let mut fx_offsets = Vec::new();
        for p in &passes {
            if let Draw::Isf { blocks, .. } = &p.draw {
                for (_, bytes) in blocks {
                    fx_offsets.push(fx_data.len() as u64);
                    fx_data.extend_from_slice(bytes);
                    fx_data.resize(fx_data.len().next_multiple_of(UNIFORM_STRIDE as usize), 0);
                }
            }
        }
        if fx_data.len() as u64 > self.fx_uniform_buf.size() {
            let size = (fx_data.len() as u64).next_power_of_two();
            self.fx_uniform_buf = Self::create_uniform_buffer(&self.gpu.device, size);
        }
        if !fx_data.is_empty() {
            self.gpu.queue.write_buffer(&self.fx_uniform_buf, 0, &fx_data);
        }

        let mut encoder =
            self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("openvj frame") });
        let mut fx_block = 0;
        for (i, p) in passes.into_iter().enumerate() {
            let draw = match p.draw {
                Draw::Custom(step) => {
                    step(&mut encoder);
                    continue;
                }
                draw => draw,
            };
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &p.target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(p.clear), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            match &draw {
                Draw::Clear | Draw::Custom(_) => {}
                Draw::Builtin(kind) => {
                    let bind_group = self.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout: &self.layout,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                    buffer: &self.uniform_buf,
                                    offset: 0,
                                    size: wgpu::BufferSize::new(size_of::<Uniforms>() as u64),
                                }),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::Sampler(&self.gpu.sampler),
                            },
                            wgpu::BindGroupEntry {
                                binding: 2,
                                resource: wgpu::BindingResource::TextureView(p.a.as_ref().unwrap_or(&self.gpu.dummy)),
                            },
                            wgpu::BindGroupEntry {
                                binding: 3,
                                resource: wgpu::BindingResource::TextureView(p.b.as_ref().unwrap_or(&self.gpu.dummy)),
                            },
                        ],
                    });
                    rp.set_pipeline(&self.pipelines[&(*kind, p.format)]);
                    rp.set_bind_group(0, &bind_group, &[(i as u64 * UNIFORM_STRIDE) as u32]);
                    rp.draw(0..p.vertices, 0..p.instances);
                }
                Draw::Isf { fx, blocks, textures } => {
                    let mut entries = Vec::new();
                    for (binding, bytes) in blocks {
                        entries.push(wgpu::BindGroupEntry {
                            binding: *binding,
                            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &self.fx_uniform_buf,
                                offset: fx_offsets[fx_block],
                                size: wgpu::BufferSize::new(bytes.len() as u64),
                            }),
                        });
                        fx_block += 1;
                    }
                    for (binding, _) in &fx.textures {
                        let view = textures.iter().find(|(b, _)| b == binding).map_or(&self.gpu.dummy, |(_, v)| v);
                        entries.push(wgpu::BindGroupEntry {
                            binding: *binding,
                            resource: wgpu::BindingResource::TextureView(view),
                        });
                    }
                    for (binding, name) in &fx.samplers {
                        let sampler =
                            if name == isf::REPEAT_SAMPLER { &self.gpu.repeat_sampler } else { &self.gpu.sampler };
                        entries.push(wgpu::BindGroupEntry {
                            binding: *binding,
                            resource: wgpu::BindingResource::Sampler(sampler),
                        });
                    }
                    let bind_group = self.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout: &fx.layout,
                        entries: &entries,
                    });
                    rp.set_pipeline(&fx.pipeline);
                    rp.set_bind_group(0, &bind_group, &[]);
                    rp.draw(0..if fx.quad { isf::QUAD_VERTICES } else { 3 }, 0..1);
                }
            }
        }
        self.gpu.queue.submit([encoder.finish()]);
        if let Some(Ok(xray)) = &mut self.assets.xray {
            xray.end_frame();
        }
    }

    /// Reads a display target back to the CPU as tightly packed RGBA8 (BGRA8 for
    /// [`Engine::shared`]). Blocks; for tests and snapshots.
    pub fn read_target(&self, target: &Target) -> Vec<u8> {
        assert!(matches!(target.format, LDR | SHARE), "only display targets can be read back");
        let (w, h) = (target.width, target.height);
        let padded = (w * 4).div_ceil(256) * 256;
        let buffer = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            target.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: None },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.gpu.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map readback buffer"));
        self.gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll device");
        let mapped = slice.get_mapped_range().expect("read mapped buffer");
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for row in mapped.chunks(padded as usize) {
            out.extend_from_slice(&row[..(w * 4) as usize]);
        }
        out
    }
}
