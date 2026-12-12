//! Translate semantic Tokyo Night colors once at the render boundary.
use ratatui::style::Color;
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Theme {
    #[default]
    Tokyo,
    Light,
    Terminal,
    Mono,
}

impl Theme {
    pub fn next(self) -> Self {
        match self {
            Self::Tokyo => Self::Light,
            Self::Light => Self::Terminal,
            Self::Terminal => Self::Mono,
            Self::Mono => Self::Tokyo,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Tokyo => "Tokyo Night",
            Self::Light => "Daylight",
            Self::Terminal => "ANSI",
            Self::Mono => "Mono",
        }
    }
    pub(crate) fn colors(self) -> [Color; 12] {
        use Color::*;
        match self {
            Self::Light => [
                Rgb(248, 249, 252),
                Rgb(220, 230, 247),
                Rgb(142, 156, 182),
                Rgb(23, 36, 64),
                Rgb(43, 58, 86),
                Rgb(72, 89, 116),
                Rgb(26, 79, 177),
                Rgb(5, 108, 66),
                Rgb(0, 100, 122),
                Rgb(103, 51, 169),
                Rgb(140, 72, 0),
                Rgb(179, 28, 51),
            ],
            Self::Terminal => [
                Reset, Reset, DarkGray, Reset, Reset, Reset, Blue, Green, Cyan, Magenta, Yellow,
                Red,
            ],
            Self::Mono | Self::Tokyo => [Reset; 12],
        }
    }
}
