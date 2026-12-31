use nixomusic_core::DomainError;
use nixomusic_io::{Config, plugins};

use crate::{
    args::{Cli, PluginAction},
    output,
};

pub fn dispatch(cli: &Cli, action: &PluginAction) -> Result<i32, DomainError> {
    let root = Config::load(cli.config.as_deref())?
        .data_directory(cli.data_dir.as_deref())?
        .join("plugins");
    let value = match action {
        PluginAction::Install { id, path } => {
            plugins::install(&root, id, path)?;
            serde_json::json!({"installed": id})
        }
        PluginAction::List => serde_json::json!({"plugins": plugins::list(&root)?}),
        PluginAction::Search { id, query } => {
            serde_json::to_value(plugins::invoke(&root, id, query)?)
                .map_err(|error| DomainError::StorageError(error.to_string()))?
        }
        PluginAction::Remove { id } => {
            plugins::remove(&root, id)?;
            serde_json::json!({"removed": id})
        }
    };
    output::print_document(cli.format, &value)
        .map_err(|error| DomainError::StorageError(error.to_string()))?;
    Ok(0)
}
