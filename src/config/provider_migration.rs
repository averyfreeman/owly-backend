//! Explicit migration for configurations that select a provider outside this release's scope.

use anyhow::{Context, Result, bail, ensure};
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::io::AsyncWriteExt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProviderChoice {
    OpenAi,
    ChatGpt,
}

impl ProviderChoice {
    pub const fn provider_id(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::ChatGpt => "openai-codex",
        }
    }
}

pub struct MigrationPlan {
    pub path: PathBuf,
    pub from_provider: String,
    pub target: ProviderChoice,
    pub changes: Vec<String>,
    original: String,
    updated: String,
}

impl MigrationPlan {
    pub async fn preview(path: impl AsRef<Path>, target: ProviderChoice) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        ensure!(
            path.is_file(),
            "Config file does not exist: {}",
            path.display()
        );
        let original = tokio::fs::read_to_string(&path)
            .await
            .with_context(|| format!("Failed to read config: {}", path.display()))?;
        let mut parsed: toml::Value = toml::from_str(&original)
            .with_context(|| format!("Failed to parse config: {}", path.display()))?;
        let table = parsed
            .as_table_mut()
            .context("Config file must contain a TOML table")?;

        let raw_provider = table.get("default_provider");
        let from_provider = match raw_provider {
            None => "openai".to_owned(),
            Some(toml::Value::String(provider)) => provider.trim().to_owned(),
            Some(_) => "<invalid>".to_owned(),
        };
        let invalid_provider_value = raw_provider.is_some_and(|value| !value.is_str());
        let mut changes = Vec::new();
        if invalid_provider_value || from_provider != target.provider_id() {
            changes.push(format!(
                "default_provider: {:?} → {:?}",
                provider_label(&from_provider),
                target.provider_id()
            ));
            table.insert(
                "default_provider".to_owned(),
                toml::Value::String(target.provider_id().to_owned()),
            );

            if table.remove("default_model").is_some() {
                changes.push(
                    "default_model: clear provider-specific selection; choose a model after migration"
                        .to_owned(),
                );
            }

            if crate::providers::canonical_provider_name(&from_provider) != target.provider_id()
                && table.remove("api_url").is_some()
            {
                changes.push(
                    "api_url: remove the previous provider endpoint; original remains in the backup"
                        .to_owned(),
                );
            }

            if !is_supported_provider(&from_provider) && table.remove("api_key").is_some() {
                changes.push(
                    "api_key: remove unsupported provider credential from active config; original remains in the backup"
                        .to_owned(),
                );
            }
        }

        if changes.is_empty() {
            changes.push(
                "No changes are needed; the selected provider is already supported".to_owned(),
            );
        }

        let updated = if changes.len() == 1 && changes[0].starts_with("No changes") {
            original.clone()
        } else {
            toml::to_string_pretty(&parsed).context("Failed to serialize migration preview")?
        };

        Ok(Self {
            path,
            from_provider: provider_label(&from_provider).to_owned(),
            target,
            changes,
            original,
            updated,
        })
    }

    pub async fn apply(self) -> Result<PathBuf> {
        ensure!(
            self.updated != self.original,
            "No migration changes are needed"
        );
        let current = tokio::fs::read_to_string(&self.path)
            .await
            .with_context(|| format!("Failed to re-read config: {}", self.path.display()))?;
        ensure!(
            current == self.original,
            "Config changed after preview; no migration was applied. Review it again."
        );

        let parent = self
            .path
            .parent()
            .context("Config path must have a parent directory")?;
        let backup_path = unique_backup_path(&self.path)?;
        let mut backup_options = tokio::fs::OpenOptions::new();
        backup_options.write(true).create_new(true);
        #[cfg(unix)]
        backup_options.mode(0o600);
        let mut backup = backup_options
            .open(&backup_path)
            .await
            .with_context(|| format!("Failed to create backup: {}", backup_path.display()))?;
        backup.write_all(self.original.as_bytes()).await?;
        backup.sync_all().await?;
        drop(backup);
        set_private_permissions(&backup_path).await?;

        let file_name = self
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("config.toml");
        let temp_path = parent.join(format!(".{file_name}.migration-{}", uuid::Uuid::new_v4()));
        let mut temporary_options = tokio::fs::OpenOptions::new();
        temporary_options.write(true).create_new(true);
        #[cfg(unix)]
        temporary_options.mode(0o600);
        let mut temporary = temporary_options.open(&temp_path).await.with_context(|| {
            format!("Failed to create temporary config: {}", temp_path.display())
        })?;
        temporary.write_all(self.updated.as_bytes()).await?;
        temporary.sync_all().await?;
        drop(temporary);
        set_private_permissions(&temp_path).await?;

        if let Err(error) = tokio::fs::rename(&temp_path, &self.path).await {
            let _ = tokio::fs::remove_file(&temp_path).await;
            bail!(
                "Could not replace config after creating backup {}: {error}",
                backup_path.display()
            );
        }
        Ok(backup_path)
    }
}

fn provider_label(provider: &str) -> &str {
    if provider.starts_with("custom:") || provider.contains("://") {
        "<custom endpoint>"
    } else {
        provider
    }
}

pub fn is_supported_provider(provider: &str) -> bool {
    let trimmed = provider.trim();
    if trimmed.starts_with("custom:") || trimmed.starts_with("anthropic-custom:") {
        return true;
    }
    matches!(
        crate::providers::canonical_provider_name(trimmed),
        "openai" | "openai-codex" | "openrouter" | "anthropic" | "gemini" | "compatible"
    )
}

fn unique_backup_path(config_path: &Path) -> Result<PathBuf> {
    let parent = config_path
        .parent()
        .context("Config path must have a parent directory")?;
    let name = config_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config.toml");
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("System clock is before UNIX epoch")?
        .as_secs();

    for suffix in 0..1000_u32 {
        let suffix = if suffix == 0 {
            String::new()
        } else {
            format!("-{suffix}")
        };
        let candidate = parent.join(format!(
            "{name}.pre-provider-migration-{timestamp}{suffix}.bak"
        ));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    bail!("Could not allocate a unique provider migration backup filename")
}

async fn set_private_permissions(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::{fs::Permissions, os::unix::fs::PermissionsExt};
        tokio::fs::set_permissions(path, Permissions::from_mode(0o600)).await?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_provider_surface_includes_approved_inference_providers() {
        assert!(is_supported_provider("openai"));
        assert!(is_supported_provider("openai-codex"));
        assert!(is_supported_provider("codex"));
        assert!(is_supported_provider("openrouter"));
        assert!(is_supported_provider("anthropic"));
        assert!(is_supported_provider("gemini"));
        assert!(is_supported_provider("google"));
        assert!(is_supported_provider("vertex"));
        assert!(is_supported_provider("compatible"));
        assert!(is_supported_provider("custom:http://localhost:11434/v1"));
        assert!(!is_supported_provider("bedrock"));
        assert!(!is_supported_provider("codex-app-server"));
    }

    #[tokio::test]
    async fn preview_removes_only_unsupported_provider_selection_and_credentials() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let original = r#"
default_provider = "bedrock"
default_model = "bedrock-fixture-model"
api_key = "fixture-retired-secret"
api_url = "https://old-provider.invalid/v1"
openai_api_key = "fixture-openai-secret"

[gateway]
host = "127.0.0.1"
port = 42617

[custom_extension]
keep_me = "preserved"
"#;
        tokio::fs::write(&path, original).await.unwrap();

        let plan = MigrationPlan::preview(&path, ProviderChoice::OpenAi)
            .await
            .unwrap();

        assert_eq!(plan.from_provider, "bedrock");
        assert!(
            plan.changes
                .iter()
                .any(|change| change.contains("default_provider"))
        );
        assert!(plan.changes.iter().any(|change| change.contains("api_key")));
        assert!(!plan.changes.join(" ").contains("fixture-retired-secret"));
        assert!(plan.updated.contains("default_provider = \"openai\""));
        assert!(!plan.updated.contains("bedrock-fixture-model"));
        assert!(!plan.updated.contains("fixture-retired-secret"));
        assert!(!plan.updated.contains("old-provider.invalid"));
        assert!(!plan.changes.join(" ").contains("old-provider.invalid"));
        assert!(plan.updated.contains("fixture-openai-secret"));
        assert!(plan.updated.contains("keep_me = \"preserved\""));
        assert_eq!(tokio::fs::read_to_string(path).await.unwrap(), original);
    }

    #[tokio::test]
    async fn applying_plan_keeps_original_in_unique_backup_and_writes_only_after_apply() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let original = "default_provider = \"bedrock\"\napi_key = \"old-secret\"\n";
        tokio::fs::write(&path, original).await.unwrap();

        let plan = MigrationPlan::preview(&path, ProviderChoice::ChatGpt)
            .await
            .unwrap();
        assert_eq!(tokio::fs::read_to_string(&path).await.unwrap(), original);

        let backup = plan.apply().await.unwrap();

        assert_eq!(tokio::fs::read_to_string(backup).await.unwrap(), original);
        let migrated = tokio::fs::read_to_string(&path).await.unwrap();
        assert!(migrated.contains("default_provider = \"openai-codex\""));
        assert!(!migrated.contains("old-secret"));
    }

    #[tokio::test]
    async fn migration_does_not_overwrite_an_existing_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        tokio::fs::write(&path, "default_provider = \"bedrock\"\n")
            .await
            .unwrap();
        let plan = MigrationPlan::preview(&path, ProviderChoice::OpenAi)
            .await
            .unwrap();

        let first_backup = plan.apply().await.unwrap();
        let second = MigrationPlan::preview(&path, ProviderChoice::ChatGpt)
            .await
            .unwrap();
        let second_backup = second.apply().await.unwrap();

        assert_ne!(first_backup, second_backup);
        assert_eq!(
            tokio::fs::read_to_string(first_backup).await.unwrap(),
            "default_provider = \"bedrock\"\n"
        );
    }

    #[tokio::test]
    async fn preview_repairs_a_non_string_provider_without_displaying_unrelated_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let original = "default_provider = 42\napi_key = \"fixture-secret\"\n";
        tokio::fs::write(&path, original).await.unwrap();

        let plan = MigrationPlan::preview(&path, ProviderChoice::OpenAi)
            .await
            .unwrap();

        assert!(plan.updated.contains("default_provider = \"openai\""));
        assert!(!plan.updated.contains("fixture-secret"));
        assert!(!plan.changes.join(" ").contains("fixture-secret"));
        assert_eq!(tokio::fs::read_to_string(path).await.unwrap(), original);
    }

    #[tokio::test]
    async fn apply_refuses_to_overwrite_a_config_changed_after_preview() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        tokio::fs::write(&path, "default_provider = \"openrouter\"\n")
            .await
            .unwrap();
        let plan = MigrationPlan::preview(&path, ProviderChoice::OpenAi)
            .await
            .unwrap();
        let intervening = "default_provider = \"google\"\ncustom_value = \"keep\"\n";
        tokio::fs::write(&path, intervening).await.unwrap();

        assert!(plan.apply().await.is_err());
        assert_eq!(tokio::fs::read_to_string(path).await.unwrap(), intervening);
    }
}
