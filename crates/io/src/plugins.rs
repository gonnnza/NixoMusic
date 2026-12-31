use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

use nixomusic_core::DomainError;
use serde::{Deserialize, Serialize};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};

const MAX_MODULE: u64 = 1024 * 1024;
const MAX_INPUT: usize = 4096;
const MAX_OUTPUT: usize = 64 * 1024;
const MAX_MEMORY: usize = 16 * 1024 * 1024;
const MAX_FUEL: u64 = 1_000_000;
const PREFIX: &str = "provider-";

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    pub title: String,
    #[serde(default)]
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_secs: Option<u32>,
    pub audio_url: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PluginResult {
    pub candidates: Vec<Candidate>,
}

fn module_path(root: &Path, id: &str) -> Result<PathBuf, DomainError> {
    if id.is_empty()
        || id.len() > 48
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
    {
        return Err(DomainError::ConfigError(
            "ID de módulo inválido: usá minúsculas ASCII, números, - o _".into(),
        ));
    }
    Ok(root.join(format!("{PREFIX}{id}.wasm")))
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, DomainError> {
    let file = fs::File::open(path).map_err(storage)?;
    if !file.metadata().map_err(storage)?.is_file() {
        return Err(invalid("el módulo debe ser un archivo regular"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_MODULE + 1)
        .read_to_end(&mut bytes)
        .map_err(storage)?;
    if bytes.len() as u64 > MAX_MODULE || !bytes.starts_with(b"\0asm") {
        return Err(invalid("se requiere un binario .wasm de hasta 1 MiB"));
    }
    Ok(bytes)
}

fn load_module(bytes: &[u8]) -> Result<(Engine, Module), DomainError> {
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module =
        Module::new(&engine, bytes).map_err(|_| invalid("WASM no válido o no compatible"))?;
    if module.imports().next().is_some() {
        return Err(invalid(
            "los módulos no pueden importar funciones, WASI ni recursos del host",
        ));
    }
    Ok((engine, module))
}

pub fn install(root: &Path, id: &str, source: &Path) -> Result<(), DomainError> {
    let path = module_path(root, id)?;
    let bytes = read_bytes(source)?;
    let (engine, module) = load_module(&bytes)?;
    // Validar ABI y límites antes de registrar el módulo.
    let _ = instantiate(&engine, &module)?;
    fs::create_dir_all(root).map_err(storage)?;
    let mut temp = tempfile::NamedTempFile::new_in(root).map_err(storage)?;
    temp.write_all(&bytes).map_err(storage)?;
    temp.as_file().sync_all().map_err(storage)?;
    temp.persist_noclobber(path)
        .map_err(|err| storage(err.error))?;
    Ok(())
}

pub fn list(root: &Path) -> Result<Vec<String>, DomainError> {
    let directory = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(storage(error)),
    };
    let mut ids = Vec::new();
    for item in directory {
        let item = item.map_err(storage)?;
        if item.file_type().map_err(storage)?.is_file()
            && let Some(id) = item
                .file_name()
                .to_str()
                .and_then(|name| name.strip_prefix(PREFIX))
                .and_then(|name| name.strip_suffix(".wasm"))
            && module_path(root, id).is_ok()
        {
            ids.push(id.to_owned());
        }
    }
    ids.sort();
    Ok(ids)
}

pub fn remove(root: &Path, id: &str) -> Result<(), DomainError> {
    fs::remove_file(module_path(root, id)?).map_err(storage)
}

pub fn invoke(root: &Path, id: &str, query: &str) -> Result<PluginResult, DomainError> {
    if query.trim().is_empty() || query.len() > MAX_INPUT || query.chars().any(char::is_control) {
        return Err(DomainError::ConfigError(
            "la consulta WASM debe ser texto imprimible de hasta 4096 bytes".into(),
        ));
    }
    let bytes = read_bytes(&module_path(root, id)?)?;
    run_module(&bytes, query)
}

fn instantiate(
    engine: &Engine,
    module: &Module,
) -> Result<(Store<StoreLimits>, wasmi::Instance), DomainError> {
    let limits = StoreLimitsBuilder::new()
        .memory_size(MAX_MEMORY)
        .table_elements(1024)
        .memories(1)
        .tables(1)
        .instances(1)
        .build();
    let mut store = Store::new(engine, limits);
    store.limiter(|limits| limits);
    store
        .set_fuel(MAX_FUEL)
        .map_err(|_| invalid("no se pudo limitar la ejecución WASM"))?;
    let instance = Linker::new(engine)
        .instantiate_and_start(&mut store, module)
        .map_err(|_| invalid("el módulo no pudo iniciarse dentro de los límites"))?;
    instance
        .get_memory(&store, "memory")
        .ok_or_else(|| invalid("falta memory"))?;
    instance
        .get_typed_func::<i32, i32>(&store, "alloc")
        .map_err(|_| invalid("falta alloc(i32) -> i32"))?;
    instance
        .get_typed_func::<(i32, i32), i64>(&store, "resolve")
        .map_err(|_| invalid("falta resolve(i32,i32) -> i64"))?;
    Ok((store, instance))
}

fn run_module(bytes: &[u8], query: &str) -> Result<PluginResult, DomainError> {
    let (engine, module) = load_module(bytes)?;
    let (mut store, instance) = instantiate(&engine, &module)?;
    let alloc = instance
        .get_typed_func::<i32, i32>(&store, "alloc")
        .map_err(|_| invalid("ABI de asignación inválida"))?;
    let resolve = instance
        .get_typed_func::<(i32, i32), i64>(&store, "resolve")
        .map_err(|_| invalid("ABI de resolución inválida"))?;
    let memory = instance
        .get_memory(&store, "memory")
        .ok_or_else(|| invalid("falta memory"))?;
    let length = query.len() as i32;
    let ptr = alloc
        .call(&mut store, length)
        .map_err(|_| invalid("alloc falló o agotó el presupuesto"))?;
    let offset = usize::try_from(ptr).map_err(|_| invalid("puntero inválido"))?;
    memory
        .write(&mut store, offset, query.as_bytes())
        .map_err(|_| invalid("entrada fuera de memoria"))?;
    let packed = resolve
        .call(&mut store, (ptr, length))
        .map_err(|_| invalid("resolve falló o agotó el presupuesto"))? as u64;
    let size = (packed & u64::from(u32::MAX)) as usize;
    let offset = (packed >> 32) as usize;
    if size == 0 || size > MAX_OUTPUT {
        return Err(invalid("salida WASM vacía o mayor a 64 KiB"));
    }
    let mut data = vec![0; size];
    memory
        .read(&store, offset, &mut data)
        .map_err(|_| invalid("salida fuera de memoria"))?;
    let result: PluginResult =
        serde_json::from_slice(&data).map_err(|_| invalid("salida JSON del módulo no válida"))?;
    if result.candidates.len() > 100
        || result.candidates.iter().any(|item| {
            item.title.trim().is_empty()
                || item.title.chars().any(char::is_control)
                || item
                    .artists
                    .iter()
                    .any(|artist| artist.chars().any(char::is_control))
                || item
                    .album
                    .as_ref()
                    .is_some_and(|album| album.chars().any(char::is_control))
                || item
                    .audio_url
                    .as_ref()
                    .is_some_and(|url| crate::downloads::validate_source(url).is_err())
        })
    {
        return Err(invalid(
            "candidatos no válidos; el módulo no puede devolver URLs con credenciales ni controles de terminal",
        ));
    }
    Ok(result)
}

fn invalid(message: &'static str) -> DomainError {
    DomainError::ProviderError {
        provider: "WASM",
        message,
    }
}

fn storage(err: impl std::fmt::Display) -> DomainError {
    DomainError::StorageError(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_structured_result_without_host_imports() {
        let text = r#"{"candidates":[{"title":"Track"}]}"#;
        let wat = format!(
            r#"(module
          (memory (export "memory") 1)
          (data (i32.const 0) "{}")
          (func (export "alloc") (param i32) (result i32) i32.const 4096)
          (func (export "resolve") (param i32 i32) (result i64) i64.const {}))"#,
            text.replace('"', "\\22"),
            text.len()
        );
        let module = wat::parse_str(wat).unwrap();
        assert_eq!(
            run_module(&module, "track").unwrap().candidates[0].title,
            "Track"
        );
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("test.wasm");
        let directory = temp.path().join("plugins");
        fs::write(&source, module).unwrap();
        install(&directory, "test", &source).unwrap();
        assert!(install(&directory, "test", &source).is_err());
        assert_eq!(list(&directory).unwrap(), ["test"]);
        assert_eq!(
            invoke(&directory, "test", "track").unwrap().candidates[0].title,
            "Track"
        );
        remove(&directory, "test").unwrap();
        assert!(list(&directory).unwrap().is_empty());
    }

    #[test]
    fn rejects_imports_and_stops_unbounded_guest() {
        let imports = wat::parse_str(r#"(module (import "host" "io" (func)))"#).unwrap();
        assert!(load_module(&imports).is_err());
        let loops = wat::parse_str(
            r#"(module
          (memory (export "memory") 1)
          (func (export "alloc") (param i32) (result i32) i32.const 0)
          (func (export "resolve") (param i32 i32) (result i64)
             (loop $again br $again) i64.const 0))"#,
        )
        .unwrap();
        assert!(run_module(&loops, "track").is_err());
    }
}
