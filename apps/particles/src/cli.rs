use myr::layout::ConfigArgs;
use std::{error::Error, ffi::OsString};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    Physarum(crate::physarum::Pattern),
    Galaxies { head_on: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub scene: Scene,
    pub count: usize,
    pub seed: u64,
    pub width: u32,
    pub fps: u32,
    pub tiles: bool,
}

pub const MIN_COUNT: usize = 100;
pub const MAX_COUNT: usize = 500_000;
pub const MIN_WIDTH: u32 = 160;
pub const MAX_WIDTH: u32 = 1920;

impl Default for Settings {
    fn default() -> Self {
        Self {
            scene: Scene::Physarum(crate::physarum::Pattern::Veins),
            count: 20_000,
            seed: 42,
            width: 640,
            fps: 30,
            tiles: false,
        }
    }
}

pub struct Options {
    pub settings: Settings,
    pub perf: bool,
    pub frame_marker: bool,
    pub frames: Option<usize>,
    pub config: ConfigArgs,
}

const HELP: &str = "myr-particles [--scene physarum|galaxies] [options]

  --particles N   Agents or stars, 100 to 500000 (default 20000)
  --seed N        Unsigned 64-bit seed for a repeatable run (default 42)
  --width N       Kitty source width, 160 to 1920 px (default 640)
  --fps N         Frame cap, 1 to 120 (default 30)
  --tiles         Split the scene into Kitty tiles
  --frame-marker  Embed a frame ID in the Kitty image for recording analysis
  --perf          Show the controls and performance inspector (default)
  --no-perf       Start with the full canvas and no inspector
  --frames N      Print a summary after 1 to 10000 animated frames and exit
  --config PATH   Override the ui.myr path
  --no-config     Skip user configuration

j/k select a field, h/l adjust, Enter chooses a value, e edits a run.
On Seed, h/l change by one. Type or paste a number and press Enter to set it.
v switches scenes, m changes preset, Space pauses, r replays, p toggles the inspector.
Focus the canvas with H and press y to copy a PNG on local macOS.
Press ? for help or q to quit.
Drag to paint Physarum or orbit the galaxies. Use :graphics to switch Kitty and text.";

pub fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Option<Options>, Box<dyn Error>> {
    let mut config = ConfigArgs::new("myr-particles");
    let mut settings = Settings::default();
    let mut perf = true;
    let mut frame_marker = false;
    let mut frames = None;
    while let Some(arg) = args.next() {
        if config.consume(&arg, &mut args)? {
            continue;
        }
        let flag = arg.to_str().ok_or("Expected a UTF-8 option")?;
        let mut value = || {
            args.next()
                .and_then(|s| s.into_string().ok())
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        let mut number = |low, high| -> Result<usize, String> {
            value()?
                .parse()
                .ok()
                .filter(|v| (low..=high).contains(v))
                .ok_or_else(|| format!("{flag} needs an integer from {low} to {high}"))
        };
        match flag {
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(None);
            }
            "--scene" => {
                settings.scene = match value()?.as_str() {
                    "galaxies" => Scene::Galaxies { head_on: false },
                    "physarum" => Scene::Physarum(crate::physarum::Pattern::Veins),
                    _ => return Err("--scene expects physarum or galaxies".into()),
                }
            }
            "--seed" => {
                settings.seed = value()?
                    .parse()
                    .map_err(|_| "--seed needs an unsigned 64-bit integer")?
            }
            "--particles" => settings.count = number(MIN_COUNT, MAX_COUNT)?,
            "--width" => settings.width = number(MIN_WIDTH as usize, MAX_WIDTH as usize)? as u32,
            "--fps" => settings.fps = number(1, 120)? as u32,
            "--frames" => frames = Some(number(1, 10000)?),
            "--tiles" => settings.tiles = true,
            "--frame-marker" => frame_marker = true,
            "--no-perf" => perf = false,
            "--perf" => perf = true,
            _ => return Err(format!("Unknown option {flag}. Try --help.").into()),
        }
    }
    Ok(Some(Options {
        config,
        frame_marker,
        settings,
        perf,
        frames,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_workload_and_bound_allocations() {
        let args = |s: &str| parse(s.split_whitespace().map(OsString::from));
        let opts = args(
            "--scene galaxies --width 320 --fps 60 --particles 1000 --seed 0 --tiles --frames 10 --no-config",
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            opts.settings,
            Settings {
                scene: Scene::Galaxies { head_on: false },
                width: 320,
                fps: 60,
                count: 1000,
                seed: 0,
                tiles: true,
            }
        );
        assert_eq!(opts.frames, Some(10));
        assert!(opts.config.path.is_none());
        assert_eq!(
            args("--seed 18446744073709551615")
                .unwrap()
                .unwrap()
                .settings
                .seed,
            u64::MAX
        );
        for bad in [
            "--particles 500001",
            "--particles 0",
            "--width 9999",
            "--width 0",
            "--fps 0",
            "--fps 121",
            "--frames 0",
            "--scene invalid",
            "--seed -1",
            "--seed 18446744073709551616",
            "--seed",
            "--typo",
        ] {
            assert!(args(bad).is_err(), "{bad}");
        }
    }
}
