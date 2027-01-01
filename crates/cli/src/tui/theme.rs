use std::{
    fs,
    io::{self, Write},
    path::Path,
};

use ratatui::style::{Color, Modifier, Style};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Theme {
    id: &'static str,
    name: &'static str,
    colors: [u32; 9],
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

const fn theme(id: &'static str, name: &'static str, colors: [u32; 9]) -> Theme {
    Theme { id, name, colors }
}

impl Default for Theme {
    fn default() -> Self {
        Self::CatppuccinMocha
    }
}

impl Theme {
    #[allow(non_upper_case_globals)]
    pub const CatppuccinMocha: Self = Self::ALL[0];
    #[allow(dead_code, non_upper_case_globals)]
    pub const TokyoNight: Self = Self::ALL[1];
    #[allow(dead_code, non_upper_case_globals)]
    pub const GruvboxDark: Self = Self::ALL[2];

    pub const ALL: [Self; 103] = [
        theme(
            "catppuccin-mocha",
            "Catppuccin Mocha",
            [
                0x1e1e2e, 0x313244, 0xcdd6f4, 0xa6adc8, 0x585b70, 0xcba6f7, 0xa6e3a1, 0xf9e2af,
                0xf38ba8,
            ],
        ),
        theme(
            "tokyo-night",
            "Tokyo Night",
            [
                0x1a1b26, 0x292e42, 0xc0caf5, 0x9aa5ce, 0x545c7e, 0x7aa2f7, 0x9ece6a, 0xe0af68,
                0xf7768e,
            ],
        ),
        theme(
            "gruvbox-dark",
            "Gruvbox Dark",
            [
                0x282828, 0x3c3836, 0xebdbb2, 0xbdae93, 0x665c54, 0x8ec07c, 0xb8bb26, 0xfabd2f,
                0xfb4934,
            ],
        ),
        theme(
            "nord",
            "Nord",
            [
                0x2e3440, 0x3b4252, 0xd8dee9, 0x81a1c1, 0x4c566a, 0x88c0d0, 0xa3be8c, 0xebcb8b,
                0xbf616a,
            ],
        ),
        theme(
            "dracula",
            "Dracula",
            [
                0x282a36, 0x44475a, 0xf8f8f2, 0xbfbfbf, 0x6272a4, 0xbd93f9, 0x50fa7b, 0xf1fa8c,
                0xff5555,
            ],
        ),
        theme(
            "one-dark",
            "One Dark",
            [
                0x282c34, 0x3e4451, 0xabb2bf, 0x5c6370, 0x4b5263, 0x61afef, 0x98c379, 0xe5c07b,
                0xe06c75,
            ],
        ),
        theme(
            "solarized-dark",
            "Solarized Dark",
            [
                0x002b36, 0x073642, 0x839496, 0x586e75, 0x073642, 0x268bd2, 0x859900, 0xb58900,
                0xdc322f,
            ],
        ),
        theme(
            "solarized-light",
            "Solarized Light",
            [
                0xfdf6e3, 0xeee8d5, 0x657b83, 0x93a1a1, 0xd3cbb7, 0x268bd2, 0x859900, 0xb58900,
                0xdc322f,
            ],
        ),
        theme(
            "monokai-pro",
            "Monokai Pro",
            [
                0x2d2a2e, 0x444344, 0xfcfcfa, 0x939293, 0x5b595c, 0xffd866, 0xa9dc76, 0xffc300,
                0xff6188,
            ],
        ),
        theme(
            "monokai-classic",
            "Monokai Classic",
            [
                0x272822, 0x3e3d32, 0xf8f8f2, 0x75715e, 0x49483e, 0xfd971f, 0xa6e22e, 0xe6db74,
                0xf92672,
            ],
        ),
        theme(
            "everforest-dark",
            "Everforest Dark",
            [
                0x2d353b, 0x343f44, 0xd3c6aa, 0x859289, 0x475258, 0xa7c080, 0xa7c080, 0xdbbc7f,
                0xe67e80,
            ],
        ),
        theme(
            "everforest-light",
            "Everforest Light",
            [
                0xfdf6e3, 0xf4f0d9, 0x5c6a72, 0x829181, 0xd3c6aa, 0x8da101, 0x8da101, 0xd8a657,
                0xe66868,
            ],
        ),
        theme(
            "kanagawa",
            "Kanagawa",
            [
                0x1f1f28, 0x2a2a37, 0xdcd7ba, 0x727169, 0x3e3e52, 0x7e9cd8, 0x98bb6c, 0xe6c384,
                0xc34043,
            ],
        ),
        theme(
            "rose-pine",
            "Rose Pine",
            [
                0x191724, 0x1f1d2e, 0xe0def4, 0x6e6a86, 0x26233a, 0xc4a7e7, 0x9ccfd8, 0xf6c177,
                0xeb6f92,
            ],
        ),
        theme(
            "rose-pine-moon",
            "Rose Pine Moon",
            [
                0x232136, 0x2a273f, 0xe0def4, 0x6e6a86, 0x393552, 0xea9a97, 0x9ccfd8, 0xf6c177,
                0xeb6f92,
            ],
        ),
        theme(
            "rose-pine-dawn",
            "Rose Pine Dawn",
            [
                0xfaf4ed, 0xfffaf3, 0x575279, 0x9893a5, 0xf2e9e1, 0x907aa9, 0x56949f, 0xea9d34,
                0xb4637a,
            ],
        ),
        theme(
            "ayu-dark",
            "Ayu Dark",
            [
                0x0b0e14, 0x131721, 0xe6e1cf, 0x565b66, 0x1f2430, 0x39bae6, 0xaad94c, 0xffd173,
                0xf07178,
            ],
        ),
        theme(
            "ayu-mirage",
            "Ayu Mirage",
            [
                0x1f2430, 0x242936, 0xcccac2, 0x707a8c, 0x343b4a, 0x5ccfe6, 0xaad94c, 0xffd173,
                0xf28779,
            ],
        ),
        theme(
            "ayu-light",
            "Ayu Light",
            [
                0xfafafa, 0xf0f0f0, 0x5c6166, 0x8a8f94, 0xd9d9d9, 0xfa8d3e, 0x86b300, 0xf2ae49,
                0xf07178,
            ],
        ),
        theme(
            "material-dark",
            "Material Dark",
            [
                0x212121, 0x303030, 0xeeeeee, 0xbdbdbd, 0x424242, 0x82aaff, 0xc3e88d, 0xffcb6b,
                0xf07178,
            ],
        ),
        theme(
            "material-light",
            "Material Light",
            [
                0xfafafa, 0xf5f5f5, 0x212121, 0x757575, 0xe0e0e0, 0x6182b8, 0x91b859, 0xf6a434,
                0xff5370,
            ],
        ),
        theme(
            "material-palenight",
            "Material Palenight",
            [
                0x292d3e, 0x444267, 0xa6accd, 0x676e95, 0x3a3f58, 0x82aaff, 0xc3e88d, 0xffcb6b,
                0xf07178,
            ],
        ),
        theme(
            "material-ocean",
            "Material Ocean",
            [
                0x0f111a, 0x1a1c25, 0x8f93a2, 0x4b526d, 0x232634, 0x84ffff, 0xc3e88d, 0xffcb6b,
                0xff5370,
            ],
        ),
        theme(
            "catppuccin-latte",
            "Catppuccin Latte",
            [
                0xeff1f5, 0xe6e9ef, 0x4c4f69, 0x6c6f85, 0xbcc0cc, 0x8839ef, 0x40a02b, 0xdf8e1d,
                0xd20f39,
            ],
        ),
        theme(
            "catppuccin-frappe",
            "Catppuccin Frappe",
            [
                0x303446, 0x414559, 0xc6d0f5, 0xa5adce, 0x626880, 0xca9ee6, 0xa6d189, 0xe5c890,
                0xe78284,
            ],
        ),
        theme(
            "catppuccin-macchiato",
            "Catppuccin Macchiato",
            [
                0x24273a, 0x363a4f, 0xcad3f5, 0xb8c0e0, 0x5b6078, 0xc6a0f6, 0xa6da95, 0xeed49f,
                0xed8796,
            ],
        ),
        theme(
            "gruvbox-light",
            "Gruvbox Light",
            [
                0xfbf1c7, 0xe0dbb7, 0x3c3836, 0x7c6f64, 0xbdae93, 0x427b58, 0x79740e, 0xb57614,
                0xcc241d,
            ],
        ),
        theme(
            "tokyo-night-storm",
            "Tokyo Night Storm",
            [
                0x24283b, 0x414868, 0xc0caf5, 0xa9b1d6, 0x565f89, 0x7aa2f7, 0x9ece6a, 0xe0af68,
                0xf7768e,
            ],
        ),
        theme(
            "tokyo-night-light",
            "Tokyo Night Light",
            [
                0xd5d6db, 0xe9e9ec, 0x343b58, 0x9699a3, 0x4c505e, 0x34548a, 0x485e30, 0x8c6c3e,
                0x8c4351,
            ],
        ),
        theme(
            "tomorrow-night",
            "Tomorrow Night",
            [
                0x1d1f21, 0x282a2e, 0xc5c8c6, 0x969896, 0x373b41, 0x81a2be, 0xb5bd68, 0xf0c674,
                0xcc6666,
            ],
        ),
        theme(
            "tomorrow-night-blue",
            "Tomorrow Night Blue",
            [
                0x002451, 0x003f8e, 0xffffff, 0xbbbbbb, 0x003f8e, 0x7285b7, 0xd1f1a9, 0xffe49a,
                0xff9da4,
            ],
        ),
        theme(
            "tomorrow-night-bright",
            "Tomorrow Night Bright",
            [
                0x000000, 0x2a2a2a, 0xeaeaea, 0x969896, 0x424242, 0xe78c45, 0xb9ca4a, 0xe7c547,
                0xd54e53,
            ],
        ),
        theme(
            "tomorrow-night-eighties",
            "Tomorrow Night Eighties",
            [
                0x2d2d2d, 0x393939, 0xcccccc, 0x999999, 0x515151, 0xcc99cc, 0x99cc99, 0xffcc66,
                0xf2777a,
            ],
        ),
        theme(
            "tomorrow",
            "Tomorrow",
            [
                0xffffff, 0xefefef, 0x4d4d4c, 0x8e908c, 0xd6d6d6, 0x4271ae, 0x718c00, 0xeab700,
                0xc82829,
            ],
        ),
        theme(
            "oceanic-next",
            "Oceanic Next",
            [
                0x1b2b34, 0x343d46, 0xc0c5ce, 0x65737e, 0x4f5b66, 0x6699cc, 0x99c794, 0xfac863,
                0xec5f67,
            ],
        ),
        theme(
            "palenight",
            "Palenight",
            [
                0x2b2e3b, 0x3a3d4f, 0xd6deeb, 0x8f93a2, 0x4b4f66, 0xc792ea, 0xc3e88d, 0xffcb6b,
                0xf07178,
            ],
        ),
        theme(
            "night-owl",
            "Night Owl",
            [
                0x011627, 0x1d3b53, 0xd6deeb, 0x637777, 0x5f7e97, 0x82aaff, 0xaddb67, 0xecc48d,
                0xef5350,
            ],
        ),
        theme(
            "light-owl",
            "Light Owl",
            [
                0xfbfbfb, 0xd6deeb, 0x403f53, 0x989fb1, 0xe0e0e0, 0x2aa298, 0x08916a, 0xe0af02,
                0xde3d3b,
            ],
        ),
        theme(
            "cobalt2",
            "Cobalt2",
            [
                0x193549, 0x122738, 0xffffff, 0x8fa3b0, 0x234e6b, 0xffb454, 0x3ad900, 0xffc400,
                0xff628c,
            ],
        ),
        theme(
            "synthwave-84",
            "Synthwave 84",
            [
                0x241b2f, 0x2a2139, 0xf4eee4, 0x7f7094, 0x34294f, 0xff7edb, 0x72f1b8, 0xfef315,
                0xfe4450,
            ],
        ),
        theme(
            "cyberpunk",
            "Cyberpunk",
            [
                0x0a0a16, 0x14142b, 0xe6e6ff, 0x6f6f96, 0x2a2a55, 0xfcee0a, 0x00ffc8, 0xff9f1c,
                0xff2a6d,
            ],
        ),
        theme(
            "vaporwave",
            "Vaporwave",
            [
                0x1a0b2e, 0x2b1753, 0xf5d6ff, 0xb38bd6, 0x4b2a7a, 0xff71ce, 0x72f1b8, 0xffd319,
                0xff4f9a,
            ],
        ),
        theme(
            "neon-city",
            "Neon City",
            [
                0x05060f, 0x111326, 0xe8f1ff, 0x7a8bb8, 0x262d4f, 0xff2bd6, 0x2bff88, 0xf9f871,
                0xff3b5c,
            ],
        ),
        theme(
            "midnight-blue",
            "Midnight Blue",
            [
                0x0a1224, 0x13203d, 0xdbe7ff, 0x7f92b8, 0x22345c, 0x5c9dff, 0x4fd6a5, 0xf5c451,
                0xff6b6b,
            ],
        ),
        theme(
            "midnight-purple",
            "Midnight Purple",
            [
                0x120a24, 0x1e1438, 0xe7defc, 0x9186b5, 0x312352, 0xa78bfa, 0x6ee7b7, 0xfcd34d,
                0xfb7185,
            ],
        ),
        theme(
            "obsidian",
            "Obsidian",
            [
                0x111111, 0x1c1c1c, 0xe8e8e8, 0x8a8a8a, 0x2e2e2e, 0x8ab4f8, 0x81c995, 0xfdd663,
                0xf28b82,
            ],
        ),
        theme(
            "carbon",
            "Carbon",
            [
                0x161616, 0x262626, 0xf2f2f2, 0x8d8d8d, 0x393939, 0x78a9ff, 0x42be65, 0xffcb6b,
                0xfa4d56,
            ],
        ),
        theme(
            "graphite",
            "Graphite",
            [
                0x1f2124, 0x2c2f33, 0xe6e9ef, 0x9aa0a6, 0x3f444a, 0x7aa2f7, 0x9ece6a, 0xe0af68,
                0xf7768e,
            ],
        ),
        theme(
            "slate",
            "Slate",
            [
                0x22272e, 0x2d333b, 0xadbac7, 0x768390, 0x444c56, 0x539bf5, 0x57ab5a, 0xc69026,
                0xe5534b,
            ],
        ),
        theme(
            "charcoal",
            "Charcoal",
            [
                0x1c1e21, 0x2a2d31, 0xd7dadb, 0x8a8f94, 0x3b4046, 0x6cb6ff, 0x6bc46d, 0xd4a72c,
                0xf47067,
            ],
        ),
        theme(
            "ash",
            "Ash",
            [
                0x232326, 0x303036, 0xd8d8de, 0x8f8f98, 0x41414a, 0xa78bfa, 0x86efac, 0xfde68a,
                0xfca5a5,
            ],
        ),
        theme(
            "snow",
            "Snow",
            [
                0xf8fafc, 0xeef2f6, 0x1e293b, 0x64748b, 0xcbd5e1, 0x2563eb, 0x16a34a, 0xd97706,
                0xdc2626,
            ],
        ),
        theme(
            "paper",
            "Paper",
            [
                0xf7f3e8, 0xece6d8, 0x3d3a33, 0x837d70, 0xcfc7b5, 0x8c5a2b, 0x4f7a28, 0xb8860b,
                0xb23a48,
            ],
        ),
        theme(
            "ivory",
            "Ivory",
            [
                0xfffff0, 0xf5f5e0, 0x333333, 0x777777, 0xd8d8c0, 0x7b5ea7, 0x2e8b57, 0xcc8800,
                0xc0392b,
            ],
        ),
        theme(
            "sepia",
            "Sepia",
            [
                0xf4ecd8, 0xe8dcc0, 0x5b4636, 0x8c7a66, 0xc9b99a, 0xa0522d, 0x6b8e23, 0xcc7722,
                0xa52a2a,
            ],
        ),
        theme(
            "sand",
            "Sand",
            [
                0xf5e6c8, 0xe8d3ad, 0x4a3b2a, 0x85705a, 0xc7ae86, 0xc27c0e, 0x4f7d3a, 0xb8860b,
                0xb31b1b,
            ],
        ),
        theme(
            "desert",
            "Desert",
            [
                0xe9d4b0, 0xd6ba8c, 0x3b2d1e, 0x7a6248, 0xb89a6a, 0xc26a1b, 0x5c7a3a, 0xb8860b,
                0xa63a2a,
            ],
        ),
        theme(
            "forest",
            "Forest",
            [
                0x1b2e1f, 0x26402b, 0xd4e7d0, 0x8caf8a, 0x355a3b, 0x6fbf73, 0xa3d977, 0xd9c26c,
                0xe06c75,
            ],
        ),
        theme(
            "jungle",
            "Jungle",
            [
                0x10261c, 0x1a3a2b, 0xc9f2df, 0x7fb59b, 0x275843, 0x38d996, 0x8be28b, 0xf2d06b,
                0xff6b7a,
            ],
        ),
        theme(
            "emerald",
            "Emerald",
            [
                0x0b241b, 0x123b2c, 0xd1fae5, 0x7fb8a0, 0x1e5a45, 0x34d399, 0x6ee7b7, 0xfbbf24,
                0xf87171,
            ],
        ),
        theme(
            "mint",
            "Mint",
            [
                0xeafaf2, 0xd4f3e5, 0x1f3d32, 0x5f8a7a, 0x9dd5bd, 0x0f9b6c, 0x16a34a, 0xca8a04,
                0xdc2626,
            ],
        ),
        theme(
            "sage",
            "Sage",
            [
                0xe8efe3, 0xd8e2cf, 0x2f3e2f, 0x6b7c6b, 0xb5c4ac, 0x5b8c5a, 0x4f8f4f, 0xb08945,
                0xb54845,
            ],
        ),
        theme(
            "olive",
            "Olive",
            [
                0x23240f, 0x32341a, 0xdcdcc0, 0x9a9b78, 0x4a4c28, 0x9aa62d, 0x8fbf3f, 0xc9a227,
                0xe05d44,
            ],
        ),
        theme(
            "moss",
            "Moss",
            [
                0x1b2418, 0x273320, 0xc9d8bd, 0x8a9e7e, 0x3c4d32, 0x7fa650, 0x9cbf4f, 0xc4a942,
                0xd16b5a,
            ],
        ),
        theme(
            "pine",
            "Pine",
            [
                0x0f231d, 0x18352c, 0xc6e3d9, 0x7fa99b, 0x275046, 0x4fbf9f, 0x5fd39a, 0xd6b65a,
                0xe06c75,
            ],
        ),
        theme(
            "teal",
            "Teal",
            [
                0x072a2e, 0x0f3f45, 0xc9f2f4, 0x7bb8bd, 0x1b5b63, 0x2dd4bf, 0x4ade80, 0xfbbf24,
                0xf87171,
            ],
        ),
        theme(
            "lagoon",
            "Lagoon",
            [
                0x062b33, 0x0e4450, 0xc6f4ff, 0x7bb8c4, 0x1a6474, 0x38bdf8, 0x34d399, 0xfcd34d,
                0xfb7185,
            ],
        ),
        theme(
            "aqua",
            "Aqua",
            [
                0x072027, 0x113a46, 0xc5f3ff, 0x74b7c9, 0x1c5a6b, 0x22d3ee, 0x4ade80, 0xfde047,
                0xf87171,
            ],
        ),
        theme(
            "ocean",
            "Ocean",
            [
                0x0b1f33, 0x12304d, 0xc9e3f7, 0x7ea6c4, 0x1e4b70, 0x3b9ef5, 0x4cc38a, 0xf2c14e,
                0xe76f51,
            ],
        ),
        theme(
            "deep-sea",
            "Deep Sea",
            [
                0x04121f, 0x0a2238, 0xb8ddf5, 0x6f9bbb, 0x123a5c, 0x00b4d8, 0x2ec4b6, 0xffdd57,
                0xff5d73,
            ],
        ),
        theme(
            "iceberg",
            "Iceberg",
            [
                0x161b26, 0x1e2636, 0xc6d4e1, 0x7b8da3, 0x2d3a4f, 0x84a9c0, 0x9fc48f, 0xd4b16a,
                0xd98b8b,
            ],
        ),
        theme(
            "frost",
            "Frost",
            [
                0xe8f1f8, 0xd6e4ef, 0x1f3448, 0x5d7a92, 0xa9c3d9, 0x2f6fa8, 0x2f8f6f, 0xb58a2a,
                0xb54747,
            ],
        ),
        theme(
            "glacier",
            "Glacier",
            [
                0xdff1f7, 0xc9e6ef, 0x17323d, 0x567b88, 0x9dc5d1, 0x1d7f9c, 0x2c8c72, 0xb8862b,
                0xb23a48,
            ],
        ),
        theme(
            "winter",
            "Winter",
            [
                0xe9eef5, 0xd5dde9, 0x1c2a3a, 0x62758d, 0xa8b8cc, 0x4c7fb8, 0x3f8f7a, 0x9c7b2e,
                0xa84a5a,
            ],
        ),
        theme(
            "aurora",
            "Aurora",
            [
                0x0b1a1f, 0x122a33, 0xc8f5e6, 0x7bb8ad, 0x1c4650, 0x7c5cff, 0x2dd4bf, 0xfbbf24,
                0xff5d8f,
            ],
        ),
        theme(
            "nebula",
            "Nebula",
            [
                0x140a24, 0x22123d, 0xeadbff, 0x9b84c4, 0x352052, 0xc084fc, 0x5eead4, 0xfbbf24,
                0xfb7185,
            ],
        ),
        theme(
            "galaxy",
            "Galaxy",
            [
                0x0b0b1f, 0x171735, 0xe4e4ff, 0x8a8ab8, 0x28284f, 0x818cf8, 0x34d399, 0xfbbf24,
                0xf472b6,
            ],
        ),
        theme(
            "cosmos",
            "Cosmos",
            [
                0x080d1a, 0x111a33, 0xdbe4ff, 0x7f90b8, 0x1f2c52, 0x60a5fa, 0x4ade80, 0xfacc15,
                0xfb7185,
            ],
        ),
        theme(
            "eclipse",
            "Eclipse",
            [
                0x141218, 0x201d26, 0xe8e3f0, 0x918a9f, 0x342f40, 0x9b7ede, 0x6ec6a0, 0xd9b45a,
                0xe06c75,
            ],
        ),
        theme(
            "twilight",
            "Twilight",
            [
                0x141a2e, 0x202a47, 0xd9e0f5, 0x8a95b5, 0x34405f, 0x8b9cf7, 0x6fd6a8, 0xe6c36a,
                0xe57a8a,
            ],
        ),
        theme(
            "dusk",
            "Dusk",
            [
                0x1c1524, 0x2a2035, 0xe9dcf2, 0x9d8db0, 0x3f3150, 0xb98ee6, 0x7fcfa0, 0xd9b36a,
                0xe2748c,
            ],
        ),
        theme(
            "dawn",
            "Dawn",
            [
                0xfdf1e7, 0xf8e3d3, 0x3b2a26, 0x8a6e66, 0xd8b9a8, 0xd9826b, 0x5fa777, 0xd9a441,
                0xc95b5b,
            ],
        ),
        theme(
            "sunrise",
            "Sunrise",
            [
                0xfff2d6, 0xfbe3b3, 0x3a2c1a, 0x8a7250, 0xd9bd8a, 0xe08a1e, 0x5f9e4a, 0xc98a1e,
                0xc94f4f,
            ],
        ),
        theme(
            "sunset",
            "Sunset",
            [
                0x2a1622, 0x3d2130, 0xf6dbe4, 0x9d7a8a, 0x5a3345, 0xf08a5d, 0x7fc78f, 0xe8b04a,
                0xe85d75,
            ],
        ),
        theme(
            "autumn",
            "Autumn",
            [
                0x2a1a10, 0x3d2618, 0xf5e0c8, 0x9c7b62, 0x5a3a24, 0xd9822b, 0x8fae3f, 0xd9a33a,
                0xd95f43,
            ],
        ),
        theme(
            "maple",
            "Maple",
            [
                0x2b1414, 0x402020, 0xf6dcd8, 0x9e7e7a, 0x5a3030, 0xe05a3f, 0x7fa85a, 0xd9a13a,
                0xd9534f,
            ],
        ),
        theme(
            "crimson",
            "Crimson",
            [
                0x2a0b12, 0x3d121b, 0xf7d9de, 0xa58088, 0x5c2530, 0xe14b5a, 0x5cb85c, 0xd9a441,
                0xff6b6b,
            ],
        ),
        theme(
            "cherry",
            "Cherry",
            [
                0xfbe9ee, 0xf5d6df, 0x3d1f29, 0x8c5b68, 0xd4b0bb, 0xd6336c, 0x4c9a5f, 0xc98a2e,
                0xd64550,
            ],
        ),
        theme(
            "rosewood",
            "Rosewood",
            [
                0x261417, 0x3a2025, 0xf0d9dd, 0x9c7c82, 0x58353c, 0xb34a5e, 0x6f9b6b, 0xc49a52,
                0xc94b5b,
            ],
        ),
        theme(
            "wine",
            "Wine",
            [
                0x231018, 0x341823, 0xefdbe2, 0x997d87, 0x522c3a, 0x9d4a6b, 0x6f9a78, 0xc49a52,
                0xc94b63,
            ],
        ),
        theme(
            "plum",
            "Plum",
            [
                0x1f1026, 0x301a3a, 0xecdcf5, 0x9d84aa, 0x4d2f5c, 0xa45cd6, 0x6fc49a, 0xd4a94e,
                0xd96b8a,
            ],
        ),
        theme(
            "grape",
            "Grape",
            [
                0x1a102b, 0x281a42, 0xe4d9fb, 0x9080b3, 0x3f2d63, 0x8b5cf6, 0x5ecf9a, 0xd4b04e,
                0xe06c9f,
            ],
        ),
        theme(
            "lavender",
            "Lavender",
            [
                0xf2ecfb, 0xe6dbf7, 0x2f2440, 0x766690, 0xc9b9e0, 0x7c5cc4, 0x4c9a78, 0xb8893a,
                0xc45a7a,
            ],
        ),
        theme(
            "violet",
            "Violet",
            [
                0x1a1226, 0x281b3a, 0xe9def7, 0x9885b0, 0x41305c, 0x9b6cf0, 0x67c99a, 0xd4ad55,
                0xe07195,
            ],
        ),
        theme(
            "iris",
            "Iris",
            [
                0x1b1430, 0x2a2048, 0xeae4ff, 0x958ebe, 0x453a6e, 0x7f6bf2, 0x5fcf9f, 0xd9b55a,
                0xe56b8c,
            ],
        ),
        theme(
            "amethyst",
            "Amethyst",
            [
                0x1d132b, 0x2d1f42, 0xeadff7, 0x9a87b0, 0x46335f, 0xa855f7, 0x5fd39a, 0xd6b24f,
                0xe0608f,
            ],
        ),
        theme(
            "coral",
            "Coral",
            [
                0x2a1717, 0x3d2222, 0xfae0d9, 0xa68a84, 0x5c3737, 0xf97363, 0x6ec48a, 0xe5b04a,
                0xe85d75,
            ],
        ),
        theme(
            "peach",
            "Peach",
            [
                0xfff1e6, 0xfae0cc, 0x3b2a20, 0x8c6e5d, 0xd9b6a0, 0xf08a5d, 0x5fa777, 0xcf9a3a,
                0xd95f5f,
            ],
        ),
        theme(
            "apricot",
            "Apricot",
            [
                0xfdf0dc, 0xf8e0b8, 0x3a2b1a, 0x8a7150, 0xd9b98a, 0xe89a3c, 0x5f9e5a, 0xc98f2e,
                0xcc5f4f,
            ],
        ),
        theme(
            "amber",
            "Amber",
            [
                0x241a08, 0x36280d, 0xf7e7c4, 0xa3926c, 0x57431c, 0xd99a1e, 0x8fae3f, 0xe0b03a,
                0xcc5a3a,
            ],
        ),
        theme(
            "gold",
            "Gold",
            [
                0x1f1a0a, 0x302810, 0xf7edc8, 0xa4976b, 0x554a22, 0xc9a227, 0x8fae4a, 0xd9b24a,
                0xcc6a3a,
            ],
        ),
        theme(
            "honey",
            "Honey",
            [
                0xfff6d9, 0xfbe8b0, 0x3a2f14, 0x8a7850, 0xd9c48a, 0xd9a520, 0x5f9a4f, 0xc98f1e,
                0xcc5f3f,
            ],
        ),
        theme(
            "coffee",
            "Coffee",
            [
                0x211712, 0x32221a, 0xebd9cd, 0xa58a7a, 0x523a2e, 0xb07a52, 0x7ea06a, 0xc9a15a,
                0xc96a5a,
            ],
        ),
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&theme| theme == self).unwrap()
    }

    pub fn name(self) -> &'static str {
        self.name
    }

    fn id(self) -> &'static str {
        self.id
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
        ] = self
            .colors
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

    #[test]
    fn themes_have_unique_ids_and_names() {
        let mut ids = Theme::ALL
            .iter()
            .map(|theme| theme.id())
            .collect::<Vec<_>>();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), Theme::ALL.len());

        let mut names = Theme::ALL
            .iter()
            .map(|theme| theme.name())
            .collect::<Vec<_>>();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Theme::ALL.len());
        assert!(Theme::ALL.len() >= 103);
    }
}
