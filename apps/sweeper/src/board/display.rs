//! Myr chooses text or images. The game chooses which artwork to show.
use myr::{graphics::Mode, layout::GraphicsPreference};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Text,
    Tiles,
    Voxel,
}

impl Style {
    pub fn preference(self) -> GraphicsPreference {
        match self {
            Self::Text => GraphicsPreference::Text,
            Self::Tiles | Self::Voxel => GraphicsPreference::Kitty,
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Tiles if cfg!(feature = "voxel") => "tiles",
            Self::Tiles => "graphics",
            Self::Voxel => "voxel",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Tiles => "Kitty tiles",
            Self::Voxel => "Voxel Island",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Display {
    pub current: Style,
    pub next: Option<Style>,
}

impl Display {
    pub fn new(mode: Mode, prefer_voxel: bool) -> Self {
        use Style::*;
        let (current, next) = match mode {
            _ if !cfg!(feature = "kitty") => (Text, None),
            Mode::Unavailable => (Text, None),
            Mode::Text => (Text, Some(Tiles)),
            Mode::Graphics if cfg!(feature = "voxel") && prefer_voxel => (Voxel, Some(Text)),
            Mode::Graphics if cfg!(feature = "voxel") => (Tiles, Some(Voxel)),
            Mode::Graphics => (Tiles, Some(Text)),
        };
        Self { current, next }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_terminals_have_no_graphical_shortcut() {
        let display = Display::new(Mode::Unavailable, true);
        assert_eq!(display.current, Style::Text);
        assert_eq!(display.next, None);
    }

    #[test]
    fn the_board_cycle_uses_only_compiled_renderers() {
        let mut display = Display::new(Mode::Text, false);
        let mut order = Vec::new();
        for _ in 0..3 {
            order.push(display.current);
            let Some(next) = display.next else { break };
            if next == Style::Text {
                break;
            }
            display = Display::new(Mode::Graphics, next == Style::Voxel);
        }
        let mut expected = vec![Style::Text];
        if cfg!(feature = "kitty") {
            expected.push(Style::Tiles)
        }
        if cfg!(feature = "voxel") {
            expected.push(Style::Voxel)
        }
        assert_eq!(order, expected);
        assert_eq!(display.next, cfg!(feature = "kitty").then_some(Style::Text));
    }
}
