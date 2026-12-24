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
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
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
        create_new(&self.path, |file| {
            self.encode(settings, BufWriter::new(file))
        })?;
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

    fn encode(&self, settings: Settings, output: impl Write) -> Result<(), Box<dyn Error>> {
        let animation = Animation {
            size: [settings.width, self.height],
            fps: settings.fps as usize,
            steps: (0..self.frames)
                .map(|i| self.start + i * self.stride)
                .collect(),
        };
        animation.encode(
            &Lab::new(settings),
            Orbit::for_scene(settings.scene),
            output,
            |_, _| Ok(()),
        )
    }
}

pub fn create_new<E: From<io::Error>>(
    path: &Path,
    write: impl FnOnce(File) -> Result<(), E>,
) -> Result<(), E> {
    let file = File::create_new(path)?;
    if let Err(error) = write(file) {
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

pub struct Animation {
    pub size: [u32; 2],
    pub fps: usize,
    steps: Vec<usize>,
}

impl Animation {
    pub fn preview(size: [u32; 2], cap: u32) -> Self {
        let fps = cap.min(15) as usize;
        let frames = 5 * fps;
        // Keep the scene's pace even for nonintegral ratios such as 24 Hz / 15 fps.
        let steps = (0..frames)
            .map(|i| (i * cap as usize + fps / 2) / fps)
            .collect();
        let pixels = size[0] as f64 * size[1] as f64 * frames as f64;
        let scale = (45_000_000. / pixels).sqrt().min(1.);
        let size = size.map(|n| ((n as f64 * scale) as u32).max(1));
        Self { size, fps, steps }
    }

    pub fn frames(&self) -> usize {
        self.steps.len()
    }

    pub fn encode_preview(
        mut self,
        lab: &Lab,
        orbit: Orbit,
        limit: usize,
        mut progress: impl FnMut([u32; 2], usize) -> io::Result<()>,
    ) -> Result<Vec<u8>, Box<dyn Error>> {
        loop {
            let mut bytes = Vec::new();
            self.encode(lab, orbit, &mut bytes, |done, total| {
                progress(self.size, done * 100 / total)
            })?;
            if bytes.len() <= limit {
                return Ok(bytes);
            }
            // GIF compression varies widely by scene. Keep the camera and timing
            // intact and leave some headroom for the new palette and pixel grid.
            let scale = 0.94 * (limit as f64 / bytes.len() as f64).sqrt();
            let size = self.size.map(|n| ((n as f64 * scale) as u32).max(1));
            if size == self.size {
                return Err("GIF exceeds the preview size limit".into());
            }
            self.size = size;
            progress(size, 0)?;
        }
    }

    fn canvases(&self, mut lab: Lab, orbit: Orbit, count: usize) -> impl Iterator<Item = Canvas> {
        let mut step = 0;
        (0..count).map(move |i| {
            let frame = i * (self.frames() - 1) / (count - 1).max(1);
            let target = self.steps[frame];
            while step < target {
                lab.advance();
                step += 1;
            }
            raster::render(&lab.world, orbit, self.size)
        })
    }

    fn encode(
        &self,
        lab: &Lab,
        orbit: Orbit,
        output: impl Write,
        mut progress: impl FnMut(usize, usize) -> io::Result<()>,
    ) -> Result<(), Box<dyn Error>> {
        // A shared palette keeps stationary stars from flickering. Sample common
        // colors less often so small planets get shades of their own.
        let sample_count = self.frames().min(9);
        let total = sample_count + self.frames();
        let mut samples = Vec::new();
        for (i, canvas) in self.canvases(lab.clone(), orbit, sample_count).enumerate() {
            let mut bins = vec![0_u32; 32 * 32 * 32];
            for &[r, g, b] in canvas.pixels() {
                let bin = |x: u8| usize::from(x >> 3);
                let count = &mut bins[bin(r) * 1024 + bin(g) * 32 + bin(b)];
                *count += 1;
                if count.is_power_of_two() || (*count < 16_384 && count.is_multiple_of(16)) {
                    samples.extend([r, g, b, 255]);
                }
            }
            progress(i + 1, total)?;
        }
        let palette = NeuQuant::new(1, 256, &samples);
        let [w, h] = self.size.map(|n| n as u16);
        let mut encoder = Encoder::new(output, w, h, &palette.color_map_rgb())?;
        // Round cumulative times. At 12 fps each frame lasts 8 or 9 centiseconds.
        let fps = self.fps;
        let time = |index: usize| (100 * index + fps / 2) / fps;
        // Neighboring pixels often repeat the same few shades of sky. Cache exact
        // matches by red and blue, checking green before reusing a palette entry.
        let mut colors = vec![None; 256 * 256];
        for (index, canvas) in self.canvases(lab.clone(), orbit, self.frames()).enumerate() {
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
                    let slot = &mut colors[usize::from(u16::from_be_bytes([r, b]))];
                    if let Some((green, index)) = *slot
                        && green == g
                    {
                        return index;
                    }
                    let index = palette.index_of(&[r, g, b, 255]) as u8;
                    *slot = Some((g, index));
                    index
                })
                .collect();
            let mut frame = Frame::from_indexed_pixels(w, h, pixels, None);
            frame.delay = (time(index + 1) - time(index)) as u16;
            encoder.write_frame(&frame)?;
            progress(sample_count + index + 1, total)?;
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
    fn preview_starts_here_and_samples_five_seconds_at_the_live_cap() {
        for cap in [1, 12, 15, 24, 30, 60, 120] {
            let clip = Animation::preview([800, 620], cap);
            assert_eq!(clip.size, [800, 620]);
            assert_eq!(clip.frames(), 5 * clip.fps);
            assert_eq!(clip.steps[0], 0);
            for (i, step) in clip.steps.iter().enumerate() {
                let expected = i as f64 * cap as f64 / clip.fps as f64;
                assert!((*step as f64 - expected).abs() <= 0.5);
            }
        }
        let clip = Animation::preview([1920, 1080], 30);
        let [w, h] = clip.size;
        assert!(w * h * clip.frames() as u32 <= 45_000_000);
        assert!((w as f32 / h as f32 - 16. / 9.).abs() < 0.005);
    }

    #[test]
    fn fitting_a_dense_gif_keeps_its_aspect_frame_count_and_delays() {
        let lab = Lab::new(Settings::default());
        let mut sizes = Vec::new();
        let bytes = Animation::preview([160, 90], 1)
            .encode_preview(&lab, Orbit::default(), 12_000, |size, _| {
                if sizes.last() != Some(&size) {
                    sizes.push(size);
                }
                Ok(())
            })
            .unwrap();
        assert!(bytes.len() <= 12_000);
        assert!(sizes.len() > 1, "{sizes:?}");
        let mut reader = gif::Decoder::new(bytes.as_slice()).unwrap();
        let [w, h] = sizes.pop().unwrap();
        assert_eq!(
            [u32::from(reader.width()), u32::from(reader.height())],
            [w, h]
        );
        assert!((w as f32 / h as f32 - 16. / 9.).abs() < 0.1);
        for _ in 0..5 {
            assert_eq!(reader.read_next_frame().unwrap().unwrap().delay, 100);
        }
        assert!(reader.read_next_frame().unwrap().is_none());
    }

    #[test]
    fn cancellation_stops_before_writing_a_partial_clip() {
        let mut bytes = Vec::new();
        let result = Animation::preview([160, 90], 30).encode(
            &Lab::new(Settings::default()),
            Orbit::default(),
            &mut bytes,
            |_, _| Err(io::ErrorKind::Interrupted.into()),
        );
        assert!(result.is_err());
        assert!(bytes.is_empty());
    }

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
