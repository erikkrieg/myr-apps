use myr::layout::ConfigArgs;
use myrsweeper::Difficulty;
use std::error::Error;

pub struct Options {
    pub difficulty: Difficulty,
    pub seed: u64,
    pub config: ConfigArgs,
    pub perf: bool,
    pub voxel: bool,
}

pub fn parse() -> Result<Option<Options>, Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1).peekable();
    if ConfigArgs::screen_tools(
        &mut args,
        "Myrsweeper",
        crate::config::definition,
        crate::config::screen_setup,
    )? {
        return Ok(None);
    }
    let mut options = Options {
        difficulty: Difficulty::Beginner,
        seed: fastrand::u64(..),
        config: ConfigArgs::new("myrsweeper"),
        perf: false,
        voxel: false,
    };
    while let Some(arg) = args.next() {
        if options.config.consume(&arg, &mut args)? {
            continue;
        }
        match arg.to_str().ok_or("Expected a UTF-8 option")? {
            #[cfg(feature = "voxel")]
            "--voxel" => options.voxel = true,
            "--perf" => options.perf = true,
            "--seed" => {
                options.seed = args
                    .next()
                    .and_then(|v| v.into_string().ok())
                    .ok_or("--seed requires a number")?
                    .parse()?
            }
            "--difficulty" => {
                let name = args
                    .next()
                    .and_then(|v| v.into_string().ok())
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
            flag => return Err(format!("Unknown argument {flag}").into()),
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
    println!("\n{}", ConfigArgs::tools_help(env!("CARGO_PKG_NAME")));
}
