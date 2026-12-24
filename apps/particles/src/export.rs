use crate::{
    Lab, Settings,
    raster::{self, Orbit},
};
use gif::{Encoder, Frame};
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

    fn encode(&self, settings: Settings, output: impl Write) -> Result<(), Box<dyn Error>> {
        let mut lab = Lab::new(settings);
        let orbit = Orbit::for_scene(settings.scene);
        let (w, h) = (settings.width as u16, self.height as u16);
        let mut encoder = Encoder::new(output, w, h, &[])?;
        // Round cumulative times. At 12 fps each frame lasts 8 or 9 centiseconds.
        let fps = settings.fps as usize;
        let time = |index: usize| (100 * index + fps / 2) / fps;
        for index in 0..self.frames {
            let steps = if index == 0 { self.start } else { self.stride };
            for _ in 0..steps {
                lab.advance();
            }
            let canvas = raster::render(&lab.world, orbit, [settings.width, self.height]);
            let mut frame = Frame::from_rgb_speed(w, h, canvas.pixels().as_flattened(), 10);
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
    fn clip_is_one_pass_of_the_clean_canvas_at_the_requested_steps() {
        let opts = cli::parse("--scene galaxies --seed 13 --particles 2000 --width 160 --height 92 --start-step 8 --stride 4 --frames 12 --fps 12 --export-gif test.gif".split_whitespace().map(Into::into))
            .unwrap().unwrap();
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
        let mut elapsed = 0;
        let mut lab = Lab::new(opts.settings);
        for i in 0..12 {
            let frame = reader.read_next_frame().unwrap().unwrap();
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
