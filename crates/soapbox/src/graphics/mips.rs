//! Smaller copies of textures, for when they are seen from far away or at a
//! slant. Without them, fine patterns flicker.

use bevy::image::{ImageFilterMode, ImageSampler};
use bevy::prelude::*;
use bevy::render::render_resource::{TextureDimension, TextureFormat, TextureUsages};
use bevy::tasks::ComputeTaskPool;

/// How much sharper textures are when seen at a slant.
const ANISOTROPY: u16 = 8;

/// Gives images their smaller copies in the frame that they arrive in, before
/// they are sent to the graphics card. Only those whose sampler wants them,
/// like the ones of glTF models.
pub(super) fn add_mips(mut events: MessageReader<AssetEvent<Image>>, mut images: ResMut<Assets<Image>>) {
    let mut work = Vec::new();
    for event in events.read() {
        let AssetEvent::Added { id } = event else { continue };
        // Tracked, materials would keep the old one.
        let Some(image) = images.get_mut_untracked(*id) else { continue };
        if wants_mips(image)
            && let Some(data) = image.data.take()
        {
            let srgb = image.texture_descriptor.format == TextureFormat::Rgba8UnormSrgb;
            work.push((*id, data, image.width() as usize, image.height() as usize, srgb));
        }
    }
    if work.is_empty() {
        return;
    }
    let done = ComputeTaskPool::get_or_init(Default::default).scope(|scope| {
        for (id, data, width, height, srgb) in work {
            scope.spawn(async move { (id, with_mips(data, width, height, srgb)) });
        }
    });
    for (id, (data, levels)) in done {
        let Some(image) = images.get_mut_untracked(id) else { continue };
        image.data = Some(data);
        image.texture_descriptor.mip_level_count = levels;
        if let ImageSampler::Descriptor(sampler) = &mut image.sampler
            && sampler.mag_filter == ImageFilterMode::Linear
            && sampler.min_filter == ImageFilterMode::Linear
        {
            sampler.anisotropy_clamp = sampler.anisotropy_clamp.max(ANISOTROPY);
        }
    }
}

fn wants_mips(image: &Image) -> bool {
    let t = &image.texture_descriptor;
    let size = t.size;
    matches!(&image.sampler, ImageSampler::Descriptor(s) if s.mipmap_filter == ImageFilterMode::Linear)
        && matches!(t.format, TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb)
        && t.dimension == TextureDimension::D2
        && t.mip_level_count == 1
        && size.depth_or_array_layers == 1
        && size.width.max(size.height) > 1
        && !t.usage.contains(TextureUsages::RENDER_ATTACHMENT)
        && image.data.as_ref().is_some_and(|d| d.len() == size.width as usize * size.height as usize * 4)
}

/// Which pixels of a row of `from` each pixel of the shorter one is made of,
/// and how much of each. Those are two, or three if `from` is odd.
fn shares(from: usize, to: usize) -> Vec<Vec<(usize, f32)>> {
    let step = from as f32 / to as f32;
    let share = |i: usize| {
        let (start, end) = (i as f32 * step, (i + 1) as f32 * step);
        let pixels = start as usize..(end.ceil() as usize).min(from);
        pixels.map(|p| (p, (end.min(p as f32 + 1.0) - start.max(p as f32)) / step)).filter(|s| s.1 > 1e-4).collect()
    };
    (0..to).map(share).collect()
}

/// All levels after each other, and how many there are.
fn with_mips(mut data: Vec<u8>, mut width: usize, mut height: usize, srgb: bool) -> (Vec<u8>, u32) {
    // Colors are added up as light, not as the numbers that stand for it.
    let light: [f32; 256] = std::array::from_fn(|i| {
        let v = i as f32 / 255.0;
        if srgb { Color::srgb(v, v, v).to_linear().red } else { v }
    });
    let back: Vec<u8> = (0..=4095)
        .map(|i| {
            let v = i as f32 / 4095.0;
            let v = if srgb { Color::linear_rgb(v, v, v).to_srgba().red } else { v };
            (v * 255.0).round() as u8
        })
        .collect();
    data.reserve_exact(data.len() / 3 + 64);
    let (mut from, mut levels) = (0, 1);
    while width.max(height) > 1 {
        let (w, h) = ((width / 2).max(1), (height / 2).max(1));
        let next = data.len();
        let across = shares(width, w);
        for down in shares(height, h) {
            for across in &across {
                let mut sum = [0.0; 4];
                for (y, tall) in &down {
                    for (x, wide) in across {
                        let at = from + (y * width + x) * 4;
                        for c in 0..3 {
                            sum[c] += light[usize::from(data[at + c])] * tall * wide;
                        }
                        sum[3] += f32::from(data[at + 3]) * tall * wide;
                    }
                }
                let color = [sum[0], sum[1], sum[2]].map(|c| back[(c * 4095.0).round() as usize]);
                data.extend(color);
                data.push(sum[3].round() as u8);
            }
        }
        (from, width, height, levels) = (next, w, h, levels + 1);
    }
    (data, levels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_level_is_there_down_to_one_pixel() {
        let (data, levels) = with_mips(vec![200; 8 * 2 * 4], 8, 2, false);
        // 8x2, 4x1, 2x1, 1x1.
        assert_eq!((data.len(), levels), ((16 + 4 + 2 + 1) * 4, 4));
        assert!(data.iter().all(|v| *v == 200));
    }

    #[test]
    fn odd_sizes_lose_nothing_at_the_edge() {
        let mut three = vec![0; 3 * 4];
        three[8..].fill(255);
        assert_eq!(with_mips(three.clone(), 3, 1, false).0[12..], [85; 4]);
        assert_eq!(with_mips(three, 1, 3, false).0[12..], [85; 4]);
        // Five become two, and the one in the middle belongs to both.
        let five: Vec<u8> = [0, 0, 250, 0, 0].iter().flat_map(|v| [*v; 4]).collect();
        assert_eq!(with_mips(five, 5, 1, false).0[20..28], [50; 8]);
    }

    #[test]
    fn colors_are_mixed_as_light() {
        let two = vec![0, 0, 0, 255, 255, 255, 255, 255];
        let (color, _) = with_mips(two.clone(), 2, 1, true);
        assert_eq!(color[8..], [188, 188, 188, 255]);
        let (numbers, _) = with_mips(two, 2, 1, false);
        assert_eq!(numbers[8..], [128, 128, 128, 255]);
    }
}
