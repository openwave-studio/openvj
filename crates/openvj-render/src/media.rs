//! Media frames: uploading decoded video, images and live input pictures.

use super::*;
use crate::visual::{FrameCx, Visual, VisualIo};

impl Engine {
    pub(crate) fn media_texture(
        &self,
        label: &str,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> wgpu::Texture {
        self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    pub(crate) fn write_media(
        &self,
        texture: &wgpu::Texture,
        data: &[u8],
        bytes_per_row: u32,
        width: u32,
        height: u32,
    ) {
        self.gpu.queue.write_texture(
            texture.as_image_copy(),
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: None },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
    }

    /// Uploads an RGBA8 frame for a media clip.
    pub fn set_media_frame(&mut self, id: ClipId, width: u32, height: u32, rgba: &[u8]) {
        assert_eq!(rgba.len(), (width * height * 4) as usize, "frame size mismatch");
        let shape = MediaShape::Rgba(width, height);
        if self.media.get(&id).is_none_or(|m| m.shape != shape) {
            let texture = self.media_texture("media", LDR, width, height);
            let view = texture.create_view(&Default::default());
            let m = MediaTexture {
                shape,
                textures: vec![texture],
                view,
                chroma: None,
                width,
                height,
                mode: 0,
                crop: [1.0; 4],
            };
            self.media.insert(id, m);
        }
        self.write_media(&self.media[&id].textures[0], rgba, width * 4, width, height);
    }

    /// True if the GPU samples BC (DXT / RGTC) textures, so [`Engine::set_media_bc`] works.
    pub fn supports_bc(&self) -> bool {
        self.gpu.device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
    }

    /// Uploads a block-compressed frame for a media clip. Requires [`Engine::supports_bc`].
    pub fn set_media_bc(&mut self, id: ClipId, frame: &BcFrame) {
        let BcFrame { layout, width, height, coded_width: cw, coded_height: ch, .. } = *frame;
        let (format, chroma_format) = layout.formats();
        let div = layout.second_divisor();
        let align = if chroma_format.is_some() { 4 * div } else { 4 };
        assert!(cw % align == 0 && ch % 4 == 0 && cw >= width && ch >= height, "bad BC frame size");
        let block_bytes = |f: wgpu::TextureFormat| f.block_copy_size(None).expect("BC format");
        let bpr = cw / 4 * block_bytes(format);
        assert_eq!(frame.data.len(), (bpr * ch / 4) as usize, "BC frame size mismatch");
        let (hw, hh) = (cw / div, frame.chroma_height);
        let chroma_bpr = chroma_format.map(|f| hw / 4 * block_bytes(f));
        if let Some(bpr) = chroma_bpr {
            assert!(hh % 4 == 0 && hh > 0, "bad chroma size");
            assert_eq!(frame.chroma.len(), (bpr * hh / 4) as usize, "BC chroma size mismatch");
        }

        let shape = MediaShape::Bc(layout, cw, ch, hh);
        if self.media.get(&id).is_none_or(|m| m.shape != shape) {
            let main = self.media_texture("media bc", format, cw, ch);
            let view = main.create_view(&Default::default());
            let mut textures = vec![main];
            let chroma = chroma_format.map(|f| {
                let t = self.media_texture("media chroma", f, hw, hh);
                let v = t.create_view(&Default::default());
                textures.push(t);
                v
            });
            // A half-size second texture's texels cover 2×2 pixels of the coded frame.
            let crop = [
                width as f32 / cw as f32,
                height as f32 / ch as f32,
                width as f32 / cw as f32,
                height as f32 / (div * hh.max(1)) as f32,
            ];
            let m = MediaTexture { shape, textures, view, chroma, width, height, mode: layout.shader_mode(), crop };
            self.media.insert(id, m);
        }
        let m = &self.media[&id];
        self.write_media(&m.textures[0], frame.data, bpr, cw, ch);
        if let Some(bpr) = chroma_bpr {
            self.write_media(&m.textures[1], frame.chroma, bpr, hw, hh);
        }
    }

    pub fn has_media(&self, id: ClipId) -> bool {
        self.media.contains_key(&id)
    }

    /// Frees GPU resources of clips that no longer exist.
    pub fn retain_clips(&mut self, alive: &HashSet<ClipId>) {
        self.thumbs.retain(|id, _| alive.contains(id));
        self.media.retain(|id, _| alive.contains(id));
    }
}

/// A clip that is one fullscreen draw: a built-in generator, or the latest frame of a file
/// or live input. It keeps nothing between frames.
pub(crate) struct ClipVisual;

impl Visual for ClipVisual {
    /// `None` while a file or input has no frame yet.
    fn record(&mut self, cx: &mut FrameCx<'_>, io: &VisualIo<'_>) -> Option<Target> {
        let VisualIo { time, inputs, .. } = *io;
        let (clip, target) = (io.clip()?, io.dst?);
        let mut u = Uniforms {
            res: [target.width as f32, target.height as f32],
            // Keep f32 precision for long sets.
            time: (time % 3600.0) as f32,
            beat: (inputs.beat % 1024.0) as f32,
            params: clip.param_values(inputs),
            uv_scale: [1.0, 1.0],
            ..Default::default()
        };
        match &clip.source {
            ClipSource::Generator { kind } => {
                u.kind = kind.shader_id();
                cx.passes.push(Pass::builtin(Some(Pipeline::Generator), target, TRANSPARENT, u, None, None));
            }
            // Files and live inputs both arrive as uploaded frames.
            _ => {
                let m = cx.media.get(&clip.id)?;
                u.uv_scale = cover_scale(m.width, m.height, target.width, target.height);
                u.mode = m.mode;
                u.crop = m.crop;
                cx.passes.push(Pass::builtin(
                    Some(Pipeline::Media),
                    target,
                    TRANSPARENT,
                    u,
                    Some(m.view.clone()),
                    m.chroma.clone(),
                ));
            }
        }
        Some(target.clone())
    }
}

/// A Layer Router clip: the picture of a layer, a group or the composition, as it was last
/// written (see [`Engine::keep_routes`]).
pub(crate) struct RouterVisual;

impl Visual for RouterVisual {
    fn record(&mut self, cx: &mut FrameCx<'_>, io: &VisualIo<'_>) -> Option<Target> {
        let ClipSource::Router { input } = &io.clip()?.source else { return None };
        cx.routes.get(input).cloned()
    }
}
