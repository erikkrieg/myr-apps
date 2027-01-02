use myr::{
    render::{Line, Span},
    theme::{InterfaceStyle, Role, Theme},
};
use myrsweeper::{Game, Phase};
use std::time::Duration;

// Leave room for a flag on every cell and the longest phase, even before the first move.
pub const FULL_STATS_WIDTH: usize = "Cleared!  00:00  Flags 480/99  Safe 381/381".len();

pub fn line(game: &Game, now: Duration, theme: Theme, width: u16) -> Line<'static> {
    let phase = match game.phase() {
        Phase::Ready => Role::Accent,
        Phase::Playing | Phase::Won => Role::Positive,
        Phase::Lost => Role::Negative,
    };
    let seconds = game.elapsed(now).as_secs();
    let time = format!("{:02}:{:02}", seconds / 60, seconds % 60);
    let flagged = game.flags();
    let mines = game.mines();
    let cleared = game.revealed();
    let safe = game.cells().len() - mines;
    let width = usize::from(width);
    let reserved = FULL_STATS_WIDTH + time.len() - "00:00".len();
    let mut stats = theme.line(game.phase().label(), phase);
    if width < reserved {
        stats
            .spans
            .push(theme.span(format!(" {time}"), Role::Accent2));
        for (flags, progress) in [
            (
                format!(" F{flagged}/{mines}"),
                format!(" S{cleared}/{safe}"),
            ),
            (format!(" F{flagged}/{mines}"), format!(" S{cleared}")),
            (format!(" F{flagged}"), format!(" S{cleared}")),
            (format!(" F{flagged}"), String::new()),
        ] {
            if stats.width() + flags.len() + progress.len() <= width {
                stats.spans.push(theme.span(flags, Role::Warning));
                stats.spans.push(theme.span(progress, Role::Positive));
                break;
            }
        }
        return stats;
    }
    stats.spans.extend([
        theme.span(format!("  {time}"), Role::Accent2),
        theme.span(format!("  Flags {flagged}/{mines}"), Role::Warning),
        theme.span(format!("  Safe {cleared}/{safe}"), Role::Positive),
    ]);

    let mut heading = Line::default();
    let difficulty = game.difficulty.label();
    let name = format!("myrsweeper · {difficulty}");
    let dimensions = format!(" · {} × {}", game.width(), game.height());
    if theme.interface_style() != InterfaceStyle::Classic {
        let location = format!("{difficulty}{dimensions}");
        if let Some(heading) = theme.try_app_heading(width as u16, "myrsweeper", &location, &stats)
        {
            return heading;
        }
    }
    let space = width.saturating_sub(reserved + 2);
    if name.chars().count() <= space {
        heading.spans.push(theme.span(name, Role::Strong));
        if heading.width() + dimensions.chars().count() <= space {
            heading.spans.push(theme.span(dimensions, Role::Muted));
        }
    } else if difficulty.len() <= space {
        heading.spans.push(theme.span(difficulty, Role::Strong));
    }
    if heading.width() > 0 {
        heading.spans.push(Span::raw(
            " ".repeat(width - heading.width() - stats.width()),
        ));
    }
    heading.spans.extend(stats.spans);
    heading
}
