//! Поиск и разбор файла конфигурации.

use crate::domain::Config;
use log::info;
use std::path::PathBuf;

/// Ищет первый существующий кандидат и разбирает его как YAML.
///
/// # Errors
///
/// Возвращает ошибку, если ни один кандидат не существует, файл не читается
/// или не разбирается; в сообщении указан путь либо список проверенных путей.
pub fn load_config(candidates: &[PathBuf]) -> Result<Config, String> {
    let path = candidates
        .iter()
        .find(|path| path.exists())
        .ok_or_else(|| {
            let checked = candidates
                .iter()
                .map(|candidate| candidate.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");

            format!("config.yaml not found; checked: {checked}")
        })?;

    info!("Loading config from {}", path.display());

    let content =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;

    serde_yaml_ng::from_str(&content).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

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

        let config = load_config(&[missing, first, second]).expect("config loads");

        assert_eq!(config.sources[0].name, "First");
    }

    #[test]
    fn missing_config_lists_checked_paths() {
        let dir = temp_dir("missing");
        let missing = dir.join("config.yaml");

        let error =
            load_config(std::slice::from_ref(&missing)).expect_err("missing config must fail");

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

        let error = load_config(std::slice::from_ref(&path)).expect_err("broken yaml must fail");

        assert!(
            error.contains(&path.display().to_string()),
            "unexpected error: {error}"
        );
    }
}
