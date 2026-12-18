//! The player's view of a cell. Every renderer uses this same visibility rule.
use myr::{
    ratatui::{buffer::Buffer, layout::Rect, style::Modifier},
    theme::{Role, Theme},
};
use myrsweeper::{Cell, Phase};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Face {
    Covered,
    Flag,
    WrongFlag,
    Mine,
    Open(u8),
}

impl Face {
    pub(crate) fn visible(cell: Cell, phase: Phase) -> Self {
        let ended = matches!(phase, Phase::Lost | Phase::Won);
        if ended && cell.flagged && !cell.mine {
            Self::WrongFlag
        } else if cell.flagged {
            Self::Flag
        } else if cell.mine && ended {
            Self::Mine
        } else if cell.revealed {
            Self::Open(cell.adjacent)
        } else {
            Self::Covered
        }
    }

    pub(crate) fn text(self) -> (char, Role) {
        match self {
            Self::WrongFlag => ('x', Role::Negative),
            Self::Flag => ('F', Role::Warning),
            Self::Mine => ('*', Role::Negative),
            Self::Covered => ('■', Role::Muted),
            Self::Open(0) => ('·', Role::Muted),
            Self::Open(count) => (
                char::from(b'0' + count),
                match count {
                    1 => Role::Accent,
                    2 => Role::Accent2,
                    3 => Role::Accent3,
                    4 => Role::Accent4,
                    _ => Role::Strong,
                },
            ),
        }
    }
}

pub(crate) struct CellText {
    pub face: Face,
    pub selected: bool,
    pub theme: Theme,
}

impl myr::ratatui::widgets::Widget for CellText {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let (symbol, role) = self.face.text();
        let flagged = matches!(self.face, Face::Flag | Face::WrongFlag);
        let theme = self.theme;
        let style = if flagged {
            theme
                .base_style()
                .patch(theme.style(role))
                .add_modifier(Modifier::REVERSED)
        } else if self.selected && theme.color {
            theme.cursor()
        } else if self.selected {
            theme.style(Role::Strong)
        } else {
            theme.style(role)
        };
        let x = area.x + area.width / 2;
        let y = area.y + area.height / 2;
        if area.width == 1 {
            let style = if self.selected {
                theme
                    .cursor()
                    .add_modifier(Modifier::REVERSED | Modifier::UNDERLINED)
            } else {
                theme.style(role)
            };
            buf[(x, y)].set_char(symbol).set_style(style);
            return;
        }
        let text = match (area.width, self.selected) {
            (2, true) => format!("›{symbol}"),
            (2, false) => format!(" {symbol}"),
            (_, true) => format!("[{symbol}]"),
            (_, false) => format!(" {symbol} "),
        };
        buf.set_string(x - 1, y, text, style);
    }
}
