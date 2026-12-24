use crate::{
    Lab, Settings,
    raster::{self, Orbit},
};
use color_quant::NeuQuant;
use gif::{Encoder, Frame};
use myr::graphics::Canvas;
use std::{
    error::Error,
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
};

pub struct Clip {
    pub path: PathBuf,
    pub height: u32,
    pub frames: usize,
    pub start: usize,
    pub stride: usize,
}

impl Clip {
    pub fn save(&self, settings: Settings) -> Result<(), Box<dyn Error>> {
        let file = File::create_new(&self.path)?;
        if let Err(error) = self.encode(settings, BufWriter::new(file)) {
            let _ = std::fs::remove_file(&self.path);
            return Err(error);
        }
        println!(
            "{} · {}×{} · {} frames · {} fps · {:.2} s",
            self.path.display(),
            settings.width,
            self.height,
            self.frames,
            settings.fps,
            self.frames as f64 / settings.fps as f64
        );
        Ok(())
    }

    fn canvases(&self, settings: Settings, count: usize) -> impl Iterator<Item = Canvas> {
        let mut lab = Lab::new(settings);
        let orbit = Orbit::for_scene(settings.scene);
        let mut step = 0;
        (0..count).map(move |i| {
            let frame = i * (self.frames - 1) / (count - 1).max(1);
            let target = self.start + frame * self.stride;
            while step < target {
                lab.advance();
                step += 1;
            }
            raster::render(&lab.world, orbit, [settings.width, self.height])
        })
    }

    fn palette(&self, settings: Settings) -> NeuQuant {
        // A shared palette keeps stationary stars from flickering. Sample common
        // colors less often so small planets get shades of their own.
        let mut samples = Vec::new();
        for canvas in self.canvases(settings, self.frames.min(9)) {
            let mut bins = vec![0_u32; 32 * 32 * 32];
            for &[r, g, b] in canvas.pixels() {
                let bin = |x: u8| usize::from(x >> 3);
                let count = &mut bins[bin(r) * 1024 + bin(g) * 32 + bin(b)];
                *count += 1;
                if count.is_power_of_two() || (*count < 16_384 && count.is_multiple_of(16)) {
                    samples.extend([r, g, b, 255]);
                }
            }
        }
        NeuQuant::new(1, 256, &samples)
    }

    fn encode(&self, settings: Settings, output: impl Write) -> Result<(), Box<dyn Error>> {
        let palette = self.palette(settings);
        let (w, h) = (settings.width as u16, self.height as u16);
        let mut encoder = Encoder::new(output, w, h, &palette.color_map_rgb())?;
        // Round cumulative times. At 12 fps each frame lasts 8 or 9 centiseconds.
        let fps = settings.fps as usize;
        let time = |index: usize| (100 * index + fps / 2) / fps;
        for (index, canvas) in self.canvases(settings, self.frames).enumerate() {
            let pixels: Vec<_> = canvas
                .pixels()
                .iter()
                .enumerate()
                .map(|(i, &rgb)| {
                    // Fixed spatial dither breaks up bands in soft halos without animated noise.
                    const BAYER: [[i8; 4]; 4] =
                        [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
                    let width = usize::from(w);
                    let offset = (BAYER[i / width % 4][i % width % 4] - 8) / 2;
                    let [r, g, b] = rgb.map(|c| c.saturating_add_signed(offset));
                    palette.index_of(&[r, g, b, 255]) as u8
                })
                .collect();
            let mut frame = Frame::from_indexed_pixels(w, h, pixels, None);
            frame.delay = (time(index + 1) - time(index)) as u16;
            encoder.write_frame(&frame)?;
        }
        encoder.into_inner()?.flush()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli;

    #[test]
    fn a_single_frame_can_use_the_smallest_canvas() {
        let opts = cli::parse(
            "--width 160 --height 1 --frames 1 --export-gif still.gif"
                .split_whitespace()
                .map(Into::into),
        )
        .unwrap()
        .unwrap();
        let mut bytes = Vec::new();
        opts.clip
            .unwrap()
            .encode(opts.settings, &mut bytes)
            .unwrap();
        let mut reader = gif::Decoder::new(bytes.as_slice()).unwrap();
        let frame = reader.read_next_frame().unwrap().unwrap();
        assert_eq!((frame.width, frame.height, frame.delay), (160, 1, 8));
        assert!(reader.read_next_frame().unwrap().is_none());
    }

    #[test]
    fn clip_is_one_pass_of_the_clean_canvas_at_the_requested_steps() {
        let args = "--scene galaxies --seed 13 --particles 2000 --width 160 --height 92
                    --start-step 8 --stride 4 --frames 12 --fps 12 --export-gif test.gif";
        let opts = cli::parse(args.split_whitespace().map(Into::into))
            .unwrap()
            .unwrap();
        let clip = opts.clip.unwrap();
        let encode = || {
            let mut bytes = Vec::new();
            clip.encode(opts.settings, &mut bytes).unwrap();
            bytes
        };
        let bytes = encode();
        assert_eq!(bytes, encode());
        let mut decoder = gif::DecodeOptions::new();
        decoder.set_color_output(gif::ColorOutput::RGBA);
        let mut reader = decoder.read_info(bytes.as_slice()).unwrap();
        assert_eq!((reader.width(), reader.height()), (160, 92));
        assert!(reader.global_palette().is_some());
        let mut elapsed = 0;
        let mut lab = Lab::new(opts.settings);
        for i in 0..12 {
            let frame = reader.read_next_frame().unwrap().unwrap();
            assert!(frame.palette.is_none());
            elapsed += frame.delay;
            assert_eq!(elapsed, ((i + 1) * 100 + 6) / 12);
            while lab.step < u64::from(8 + 4 * i) {
                lab.advance();
            }
            let pixels = raster::render(&lab.world, Orbit::default(), [160, 92]);
            let error: u64 = frame
                .buffer
                .chunks_exact(4)
                .zip(pixels.pixels())
                .map(|(actual, expected)| {
                    assert_eq!(actual[3], 255);
                    (0..3)
                        .map(|channel| u64::from(actual[channel].abs_diff(expected[channel])))
                        .sum::<u64>()
                })
                .sum();
            assert!(
                error < 160 * 92 * 3 * 3,
                "frame {i} differs from the canvas at step {}",
                lab.step
            );
        }
        assert!(reader.read_next_frame().unwrap().is_none());
        assert_eq!(reader.repeat(), gif::Repeat::Finite(0));
    }
}
