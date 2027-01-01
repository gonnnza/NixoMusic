use std::{fs, path::Path};

use nixomusic_core::DomainError;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Es,
    En,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::Es, Self::En];

    pub fn code(self) -> &'static str {
        match self {
            Self::Es => "es",
            Self::En => "en",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Es => "Español",
            Self::En => "English",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Es => Self::En,
            Self::En => Self::Es,
        }
    }

    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("language.txt");
        match fs::read_to_string(path).unwrap_or_default().trim() {
            "en" | "English" => Self::En,
            _ => Self::Es,
        }
    }

    pub fn save(self, data_dir: &Path) -> Result<(), DomainError> {
        fs::create_dir_all(data_dir).map_err(|e| {
            DomainError::StorageError(format!("cannot create {}: {e}", data_dir.display()))
        })?;
        let path = data_dir.join("language.txt");
        fs::write(&path, self.code())
            .map_err(|e| DomainError::StorageError(format!("cannot write {}: {e}", path.display())))
    }
}

pub fn tr(lang: Language, es: &'static str, en: &'static str) -> &'static str {
    match lang {
        Language::Es => es,
        Language::En => en,
    }
}
