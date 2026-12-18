use myrsweeper::Difficulty;
use std::{error::Error, path::PathBuf};

pub struct Options {
    pub difficulty: Difficulty,
    pub seed: u64,
    pub config: Option<PathBuf>,
    pub perf: bool,
    pub voxel: bool,
}

pub fn parse() -> Result<Option<Options>, Box<dyn Error>> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|p| p.join("myrsweeper/ui.myr"));
    let mut options = Options {
        difficulty: Difficulty::Beginner,
        seed: fastrand::u64(..),
        config,
        perf: false,
        voxel: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            #[cfg(feature = "voxel")]
            "--voxel" => options.voxel = true,
            "--perf" => options.perf = true,
            "--no-config" => options.config = None,
            "--config" => {
                options.config = Some(args.next().ok_or("--config requires a path")?.into())
            }
            "--seed" => options.seed = args.next().ok_or("--seed requires a number")?.parse()?,
            "--difficulty" => {
                let name = args
                    .next()
                    .ok_or("--difficulty requires beginner, intermediate or expert")?;
                options.difficulty = Difficulty::ALL
                    .into_iter()
                    .find(|d| d.label().eq_ignore_ascii_case(&name))
                    .ok_or("Unknown difficulty")?;
            }
            "--help" | "-h" => {
                help();
                return Ok(None);
            }
            _ => return Err(format!("Unknown argument {arg}").into()),
        }
    }
    Ok(Some(options))
}

fn help() {
    println!(
        "myrsweeper [--difficulty beginner|intermediate|expert] [--seed NUMBER]
           [--perf] [--config PATH | --no-config]

Use hjkl or the arrows to move. Enter or click to reveal, f or right-click to flag.
Press n for a new game, ? for help and q to quit.
The title shows time, flags and safe cells. Press t for status and Esc to return.
Drag the slider or run :zoomIn or :zoomOut. Click Fit or press = to fit the board.
Use --perf to start with performance metrics or :perf to toggle them.
Configuration lives in $XDG_CONFIG_HOME/myrsweeper/ui.myr or ~/.config/myrsweeper/ui.myr."
    );
    #[cfg(feature = "kitty")]
    println!("On supported terminals, :graphics switches text and Kitty graphics.");
    #[cfg(all(feature = "kitty", not(feature = "voxel")))]
    println!("Press v on the board to switch between tiles and text.");
    #[cfg(feature = "voxel")]
    println!(
        "Use --voxel to start in Voxel Island. Press v to cycle tiles, voxel and text.
In Voxel Island, m pauses motion, d changes clues, u cycles cursors and r replays a loss."
    );
}
