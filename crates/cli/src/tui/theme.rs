use ratatui::style::{Color, Modifier, Style};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Theme {
    #[default]
    CatppuccinMocha,
}

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub background: Color,
    pub surface: Color,
    pub text: Color,
    pub muted: Color,
    pub border: Color,
    pub accent: Color,
    pub success: Color,
    pub warning: Color,
    pub error: Color,
}

impl Palette {
    pub fn selection(self) -> Style {
        Style::default()
            .fg(self.accent)
            .bg(self.surface)
            .add_modifier(Modifier::BOLD)
    }

    pub fn tab(self) -> Style {
        Style::default()
            .fg(self.background)
            .bg(self.accent)
            .add_modifier(Modifier::BOLD)
    }
}

impl Theme {
    pub fn palette(self) -> Palette {
        let [
            background,
            surface,
            text,
            muted,
            border,
            accent,
            success,
            warning,
            error,
        ] = match self {
            Self::CatppuccinMocha => [
                0x1e1e2e, 0x313244, 0xcdd6f4, 0xa6adc8, 0x585b70, 0xcba6f7, 0xa6e3a1, 0xf9e2af,
                0xf38ba8,
            ],
        }
        .map(|rgb| Color::Rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8));
        Palette {
            background,
            surface,
            text,
            muted,
            border,
            accent,
            success,
            warning,
            error,
        }
    }
}
