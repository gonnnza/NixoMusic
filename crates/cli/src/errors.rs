use nixomusic_core::DomainError;

use crate::args::OutputFormat;

pub fn report_error(format: OutputFormat, error: &DomainError) {
    match format {
        OutputFormat::Human => eprintln!("error [{}]: {error}", error.code()),
        OutputFormat::Json | OutputFormat::Jsonl => {
            let payload = serde_json::json!({
                "error": {
                    "code": error.code(),
                    "message": error.to_string(),
                    "path": error.path().map(|p| p.display().to_string()),
                }
            });
            eprintln!("{payload}");
        }
    }
}
