use std::{
    fs,
    io::{self, Write},
    path::Path,
};

use ratatui::style::{Color, Modifier, Style};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Theme {
    #[default]
    CatppuccinMocha,
    TokyoNight,
    GruvboxDark,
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
    pub const ALL: [Self; 3] = [Self::CatppuccinMocha, Self::TokyoNight, Self::GruvboxDark];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&theme| theme == self).unwrap()
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::CatppuccinMocha => "Catppuccin Mocha",
            Self::TokyoNight => "Tokyo Night",
            Self::GruvboxDark => "Gruvbox Dark",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::CatppuccinMocha => "catppuccin-mocha",
            Self::TokyoNight => "tokyo-night",
            Self::GruvboxDark => "gruvbox-dark",
        }
    }

    pub fn load(data_dir: &Path) -> Self {
        fs::read_to_string(data_dir.join("tui-theme"))
            .ok()
            .and_then(|saved| {
                Self::ALL
                    .into_iter()
                    .find(|theme| theme.id() == saved.trim())
            })
            .unwrap_or_default()
    }

    pub fn save(self, data_dir: &Path) -> io::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(data_dir)?;
        writeln!(file, "{}", self.id())?;
        file.as_file().sync_all()?;
        file.persist(data_dir.join("tui-theme"))?;
        Ok(())
    }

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
            Self::TokyoNight => [
                0x1a1b26, 0x292e42, 0xc0caf5, 0x9aa5ce, 0x545c7e, 0x7aa2f7, 0x9ece6a, 0xe0af68,
                0xf7768e,
            ],
            Self::GruvboxDark => [
                0x282828, 0x3c3836, 0xebdbb2, 0xbdae93, 0x665c54, 0x8ec07c, 0xb8bb26, 0xfabd2f,
                0xfb4934,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_each_theme_and_defaults_on_invalid_preferences() {
        let directory = tempfile::tempdir().unwrap();
        assert_eq!(Theme::load(directory.path()), Theme::CatppuccinMocha);
        for theme in Theme::ALL {
            theme.save(directory.path()).unwrap();
            assert_eq!(Theme::load(directory.path()), theme);
        }
        fs::write(directory.path().join("tui-theme"), "unknown").unwrap();
        assert_eq!(Theme::load(directory.path()), Theme::default());
    }
}
