use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    Human,
    Json,
    Jsonl,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum RemoteProvider {
    Musicbrainz,
    Youtube,
    Ytmusic,
}

#[derive(Debug, Parser)]
#[command(name = "nixomusic", version, about = "Suite de música para PC en Rust")]
pub struct Cli {
    #[arg(long, global = true, value_enum, default_value_t = OutputFormat::Human)]
    pub format: OutputFormat,

    #[arg(long, global = true)]
    pub config: Option<PathBuf>,

    #[arg(long, global = true)]
    pub data_dir: Option<PathBuf>,

    #[arg(short, long, global = true, conflicts_with = "quiet")]
    pub verbose: bool,

    #[arg(short, long, global = true)]
    pub quiet: bool,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Lee tags y propiedades de un archivo sin modificar nada ni crear BD
    Inspect {
        path: PathBuf,
        /// Guardá la portada embebida en un archivo nuevo, sin sobrescribir
        #[arg(long)]
        artwork_out: Option<PathBuf>,
    },

    /// Reproduce un archivo local en el dispositivo de audio predeterminado
    Play { path: PathBuf },

    /// Escanea directorios y actualiza el catálogo SQLite
    Scan {
        paths: Vec<PathBuf>,
        #[arg(long)]
        exclude: Vec<PathBuf>,
        #[arg(long)]
        min_duration_secs: Option<u32>,
        #[arg(long)]
        dry_run: bool,
    },

    /// Lista pistas del catálogo
    List {
        #[arg(long)]
        artist: Option<String>,
        #[arg(long)]
        album: Option<String>,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        missing: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        offset: Option<usize>,
        #[arg(long, default_value = "title")]
        sort: String,
    },

    /// Muestra el detalle completo de una pista por id o ruta
    Info { id_or_path: String },

    /// Audita tags faltantes y posibles duplicados en el catálogo
    Audit {
        path: Option<PathBuf>,
        #[arg(long)]
        fail_on_issues: bool,
    },

    /// Muestra o inicializa la configuración
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },

    /// Consulta explícitamente un proveedor online sin modificar la biblioteca
    Metadata {
        #[command(subcommand)]
        action: MetadataAction,
    },

    /// Gestiona descargas de audio desde URLs HTTPS directas y autorizadas
    Download {
        #[command(subcommand)]
        action: DownloadAction,
    },
    /// Administra módulos WASM aislados
    Plugin {
        #[command(subcommand)]
        action: PluginAction,
    },
}

#[derive(Debug, Subcommand)]
pub enum DownloadAction {
    /// Guarda una descarga en cola sin acceder a la red
    Add {
        url: String,
        #[arg(long)]
        name: String,
    },
    List,
    /// Ejecuta la descarga en primer plano o continúa un archivo parcial
    Resume {
        id: i64,
    },
    /// Solicita pausar la descarga, incluso desde otra terminal
    Pause {
        id: i64,
    },
    /// Elimina el registro y los archivos gestionados de una descarga inactiva
    Remove {
        id: i64,
    },
    /// Abre la URL directa en el descargador externo configurado
    External {
        url: String,
    },
    /// Edita los tags de una descarga completa
    Tag {
        id: i64,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        artist: Option<String>,
        #[arg(long)]
        album: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum PluginAction {
    Install { id: String, path: PathBuf },
    List,
    Search { id: String, query: String },
    Remove { id: String },
}

#[derive(Debug, Subcommand)]
pub enum MetadataAction {
    Search {
        #[arg(value_enum)]
        provider: RemoteProvider,
        query: String,
        #[arg(long, default_value_t = 8, value_parser = clap::value_parser!(u8).range(1..=25))]
        limit: u8,
    },
    Match {
        #[arg(value_enum)]
        provider: RemoteProvider,
        id_or_path: String,
        #[arg(long, default_value_t = 15, value_parser = clap::value_parser!(u8).range(1..=25))]
        limit: u8,
    },
}

#[derive(Debug, Subcommand)]
pub enum ConfigAction {
    Show,
    Init {
        #[arg(long)]
        path: Option<PathBuf>,
    },
}
