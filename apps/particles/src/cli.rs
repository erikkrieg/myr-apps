use crate::{
    export::Clip,
    scene::{Scene, Tool},
    space::flow::BinaryOrbit,
};
use myr::layout::ConfigArgs;
use std::{error::Error, ffi::OsString};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub scene: Scene,
    pub tool: Tool,
    pub binary: BinaryOrbit,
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

impl Settings {
    pub fn with_scene(self, scene: Scene) -> Self {
        if self.scene.same_kind(scene) {
            Self { scene, ..self }
        } else {
            Self {
                scene,
                tool: scene.tools()[0],
                ..self
            }
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            scene: Scene::ALL[0],
            tool: Tool::Paint,
            binary: BinaryOrbit {
                ratio: 1,
                separation: 24,
            },
            count: 20_000,
            seed: 42,
            width: 640,
            fps: 30,
            tiles: false,
        }
    }
}

pub struct Options {
    pub clip: Option<Clip>,
    pub settings: Settings,
    pub perf: bool,
    pub frame_marker: bool,
    pub frames: Option<usize>,
    pub config: ConfigArgs,
}

const HELP: &str = "myr-particles [options]

Options
  --scene NAME    physarum (default), galaxies, tidal, lensing, photons, disk, binary,
                  supernova, planets
  --preset NAME   Initial preset for this scene (see the Inspector for choices)
  --particles N   Agents, tracers, stars or photon trail samples, 100 to 500000 (default 20000)
  --seed N        Unsigned 64-bit seed for a repeatable run (default 42)
  --width N       Kitty or GIF width, 160 to 1920 px (default 640)
  --fps N         Terminal cap, 1 to 120 (default 30), or GIF rate, 1 to 100 (default 12)
  --tiles         Split the scene into Kitty tiles
  --frame-marker  Embed a frame ID in the Kitty image for recording analysis
  --perf          Show the controls and performance inspector (default)
  --no-perf       Start with the full canvas and no inspector
  --frames N      Export or benchmark 1 to 10000 frames and exit
  --export-gif PATH  Write a single play of the canvas to a new GIF (default 60 frames)
  --height N      GIF height in pixels (default 16:9, maximum 1080)
  --start-step N  Advance before rendering the first GIF frame (default 0)
  --stride N      Simulation steps between GIF frames (default 1)
  --config PATH   Override the ui.myr path
  --no-config     Skip user configuration

j/k select a field, h/l adjust, Enter chooses a value, e edits a run.
On Seed, h/l change by one. Type or paste a number and press Enter to set it.
v switches scenes, m changes preset, a cycles tools, b starts a binary merger.
Space pauses, r replays, p toggles the inspector.
Focus the canvas with H and press y to copy a PNG on local macOS.
Press G to set GIF duration, frame rate and resolution, or g for a quick preview.
In Edit run and GIF settings, use h/l to adjust, i to edit, Tab to move.
Esc leaves Insert. In Normal, press s then Enter to apply or Esc to discard.
After playback, press Enter for Save As, then Tab and Enter to save the path.
Press ? for help or q to quit.
Click or drag to use the selected tool. Right-drag to orbit a 3D scene.
Use :graphics to switch Kitty and text.";

pub fn parse(args: impl Iterator<Item = OsString>) -> Result<Option<Options>, Box<dyn Error>> {
    let mut args = args.peekable();
    if ConfigArgs::screen_tools(
        &mut args,
        "Myr Particles",
        crate::view::definition,
        crate::view::setup,
    )? {
        return Ok(None);
    }
    let mut config = ConfigArgs::new("myr-particles");
    let mut settings = Settings::default();
    let mut perf = true;
    let mut frame_marker = false;
    let mut frames = None;
    let mut preset = None;
    let mut output = None;
    let mut height = None;
    let mut start = None;
    let mut stride = None;
    let mut fps = None;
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
                println!(
                    "{HELP}\n\n{}",
                    ConfigArgs::tools_help(env!("CARGO_PKG_NAME"))
                );
                return Ok(None);
            }
            "--scene" => {
                let name = value()?;
                let scene = Scene::ALL
                    .into_iter()
                    .find(|s| s.name() == name)
                    .ok_or_else(|| format!("Unknown scene {name}. Try --help."))?;
                settings = settings.with_scene(scene);
            }
            "--preset" => preset = Some(value()?),
            "--seed" => {
                settings.seed = value()?
                    .parse()
                    .map_err(|_| "--seed needs an unsigned 64-bit integer")?
            }
            "--particles" => settings.count = number(MIN_COUNT, MAX_COUNT)?,
            "--width" => settings.width = number(MIN_WIDTH as usize, MAX_WIDTH as usize)? as u32,
            "--fps" => fps = Some(number(1, 120)? as u32),
            "--export-gif" => output = Some(args.next().ok_or("--export-gif needs a path")?),
            "--height" => height = Some(number(1, 1080)? as u32),
            "--start-step" => start = Some(number(0, 1_000_000)?),
            "--stride" => stride = Some(number(1, 10_000)?),
            "--frames" => frames = Some(number(1, 10000)?),
            "--tiles" => settings.tiles = true,
            "--frame-marker" => frame_marker = true,
            "--no-perf" => perf = false,
            "--perf" => perf = true,
            _ => return Err(format!("Unknown option {flag}. Try --help.").into()),
        }
    }
    if let Some(value) = preset {
        let choices = settings.scene.presets();
        let (scene, _) = choices
            .iter()
            .find(|(_, label)| {
                label.eq_ignore_ascii_case(&value.replace('-', " "))
                    || label.eq_ignore_ascii_case(&value)
            })
            .ok_or_else(|| {
                format!(
                    "--preset for {} expects one of {}",
                    settings.scene.name(),
                    choices
                        .iter()
                        .map(|(_, label)| *label)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })?;
        settings = settings.with_scene(*scene);
    }
    let clip = if let Some(path) = output {
        settings.fps = fps.unwrap_or(12);
        if settings.fps > 100 {
            return Err("GIF delays use hundredths of a second. Use --fps 1 to 100.".into());
        }
        if frame_marker || settings.tiles {
            return Err("--frame-marker and --tiles apply only to terminal runs".into());
        }
        Some(Clip {
            path: path.into(),
            height: height.unwrap_or((settings.width * 9 + 8) / 16),
            frames: frames.unwrap_or(60),
            start: start.unwrap_or(0),
            stride: stride.unwrap_or(1),
        })
    } else {
        if height.is_some() || start.is_some() || stride.is_some() {
            return Err("--height, --start-step and --stride require --export-gif PATH".into());
        }
        settings.fps = fps.unwrap_or(settings.fps);
        None
    };
    Ok(Some(Options {
        clip,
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
    fn config_tools_exit_before_starting_a_run() {
        let dir = tempfile::tempdir().unwrap();
        let run = |flag: &str, path: &std::path::Path| {
            parse([OsString::from(flag), path.as_os_str().to_owned()].into_iter())
        };
        let path = dir.path().join("particles.json");
        assert!(run("--export-catalog", &path).unwrap().is_none());
        let catalog = myr::layout::catalog::Catalog::read(path).unwrap();
        assert_eq!(catalog.application, "Myr Particles");

        let config = dir.path().join("ui.myr");
        std::fs::write(&config, "pane choices { filter: { location: 'screen' } }").unwrap();
        assert!(run("--check-config", &config).unwrap().is_none());
        std::fs::write(&config, "pane choices { filter: { location: 'outside' } }").unwrap();
        assert!(run("--check-config", &config).is_err());
        assert!(
            catalog
                .resolve(&myr::layout::read(&config).unwrap())
                .is_err()
        );
    }

    #[test]
    fn clip_defaults_and_options_are_separate_from_benchmarks() {
        let parse_args = |s: &str| parse(s.split_whitespace().map(OsString::from));
        let clip = parse_args("--export-gif book.gif --width 800")
            .unwrap()
            .unwrap();
        assert_eq!(clip.settings.fps, 12);
        let clip = clip.clip.unwrap();
        assert_eq!(
            (clip.frames, clip.height, clip.start, clip.stride),
            (60, 450, 0, 1)
        );
        let live = parse_args("--fps 120 --frames 7").unwrap().unwrap();
        assert!(live.clip.is_none());
        assert_eq!(live.frames, Some(7));
        assert_eq!(live.settings.fps, 120);
        for invalid in [
            "--export-gif",
            "--height 500",
            "--stride 1",
            "--start-step 1",
            "--export-gif x --stride 0",
            "--export-gif x --height 1081",
            "--export-gif x --tiles",
            "--frame-marker --export-gif x",
            "--fps 101 --export-gif x",
        ] {
            assert!(parse_args(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn every_scene_and_preset_can_start_a_benchmark() {
        for family in Scene::ALL {
            for &(scene, label) in family.presets() {
                let name = label.to_lowercase().replace(' ', "-");
                let options = parse(
                    ["--preset", &name, "--scene", family.name(), "--frames", "2"]
                        .into_iter()
                        .map(Into::into),
                )
                .unwrap()
                .unwrap();
                assert_eq!(options.settings.scene, scene);
                assert_eq!(options.settings.tool, scene.tools()[0]);
                assert_eq!(options.frames, Some(2));
            }
        }
        assert!(
            parse(
                ["--scene", "disk", "--preset", "flyby"]
                    .into_iter()
                    .map(Into::into)
            )
            .is_err()
        );
    }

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
                tool: Tool::Orbit,
                binary: Settings::default().binary,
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
