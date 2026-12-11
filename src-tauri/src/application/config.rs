//! Поиск, разбор и кэширование файла конфигурации.

use crate::domain::Config;
use log::info;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// Отпечаток файла: время изменения и размер.
#[derive(PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    length: u64,
}

/// Последний разобранный конфиг вместе с отпечатком его файла.
struct CachedConfig {
    path: PathBuf,
    stamp: FileStamp,
    config: Arc<Config>,
}

/// Кэш конфига: файл перечитывается только когда изменился на диске.
#[derive(Default)]
pub(crate) struct ConfigCache {
    cached: Mutex<Option<CachedConfig>>,
}

impl ConfigCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Отдаёт конфиг из первого существующего кандидата.
    ///
    /// # Errors
    ///
    /// Возвращает ошибку, если ни один кандидат не существует, файл не читается
    /// или не разбирается; в сообщении указан путь либо список проверенных путей.
    pub(crate) fn load(&self, candidates: &[PathBuf]) -> Result<Arc<Config>, String> {
        let path = find_existing(candidates)?;
        let stamp = stamp_of(path);

        if let Ok(cached) = self.cached.lock() {
            if let Some(cached) = cached.as_ref() {
                if cached.path == path && cached.stamp == stamp {
                    return Ok(Arc::clone(&cached.config));
                }
            }
        }

        let config = Arc::new(parse_config_file(path)?);

        if let Ok(mut cached) = self.cached.lock() {
            *cached = Some(CachedConfig {
                path: path.to_path_buf(),
                stamp,
                config: Arc::clone(&config),
            });
        }

        Ok(config)
    }
}

/// Возвращает первый существующий кандидат в порядке приоритета.
fn find_existing(candidates: &[PathBuf]) -> Result<&Path, String> {
    candidates.iter().find(|path| path.exists()).map_or_else(
        || {
            let checked = candidates
                .iter()
                .map(|candidate| candidate.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");

            Err(format!("config.yaml not found; checked: {checked}"))
        },
        |path| Ok(path.as_path()),
    )
}

fn stamp_of(path: &Path) -> FileStamp {
    fs::metadata(path).map_or(
        FileStamp {
            modified: None,
            length: 0,
        },
        |metadata| FileStamp {
            modified: metadata.modified().ok(),
            length: metadata.len(),
        },
    )
}

fn parse_config_file(path: &Path) -> Result<Config, String> {
    info!("Loading config from {}", path.display());

    let content =
        fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;

    serde_yaml_ng::from_str(&content).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    #![expect(clippy::expect_used, reason = "проверки в тестах падают осознанно")]

    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("api-client-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");

        dir
    }

    fn write_config(dir: &Path, file: &str, source: &str) -> PathBuf {
        let path = dir.join(file);
        fs::write(
            &path,
            format!("sources:\n  - name: {source}\n    base_url: https://example.test\n"),
        )
        .expect("write config");

        path
    }

    #[test]
    fn loads_the_first_existing_candidate() {
        let dir = temp_dir("first-existing");
        let missing = dir.join("missing.yaml");
        let first = write_config(&dir, "first.yaml", "First");
        let second = write_config(&dir, "second.yaml", "Second");

        let config = ConfigCache::new()
            .load(&[missing, first, second])
            .expect("config loads");

        assert_eq!(config.sources[0].name, "First");
    }

    #[test]
    fn missing_config_lists_checked_paths() {
        let dir = temp_dir("missing");
        let missing = dir.join("config.yaml");

        let error = ConfigCache::new()
            .load(std::slice::from_ref(&missing))
            .expect_err("missing config must fail");

        assert!(error.contains("not found"), "unexpected error: {error}");
        assert!(
            error.contains(&missing.display().to_string()),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn broken_yaml_reports_the_file_path() {
        let dir = temp_dir("broken");
        let path = dir.join("broken.yaml");
        fs::write(&path, "sources: [").expect("write broken config");

        let error = ConfigCache::new()
            .load(std::slice::from_ref(&path))
            .expect_err("broken yaml must fail");

        assert!(
            error.contains(&path.display().to_string()),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn unchanged_file_is_not_parsed_again() {
        let dir = temp_dir("cache-hit");
        let path = write_config(&dir, "config.yaml", "First");
        let cache = ConfigCache::new();

        let first = cache.load(std::slice::from_ref(&path)).expect("first load");
        let second = cache
            .load(std::slice::from_ref(&path))
            .expect("second load");

        assert!(
            Arc::ptr_eq(&first, &second),
            "unchanged file must be reused, not parsed again"
        );
    }

    #[test]
    fn changed_file_is_parsed_again() {
        let dir = temp_dir("cache-miss");
        let path = write_config(&dir, "config.yaml", "First");
        let cache = ConfigCache::new();

        let first = cache.load(std::slice::from_ref(&path)).expect("first load");
        let rewritten = write_config(&dir, "config.yaml", "Second-Source-With-Longer-Name");
        let second = cache
            .load(std::slice::from_ref(&rewritten))
            .expect("second load");

        assert_eq!(first.sources[0].name, "First");
        assert_eq!(second.sources[0].name, "Second-Source-With-Longer-Name");
    }
}
