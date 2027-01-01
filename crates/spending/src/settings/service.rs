use std::sync::Arc;

use anyhow::Result;
use tokio::sync::Mutex;
use wealthfolio_core::accounts::{account_supports_purpose, AccountPurpose};

use super::model::{SpendingSettings, SpendingSettingsUpdate};
use super::traits::SpendingSettingsRepositoryTrait;
use super::{SETTING_KEY_ACCOUNT_IDS, SETTING_KEY_ENABLED, SETTING_KEY_EXCLUDED_CATEGORY_IDS};

pub struct SpendingSettingsService {
    repo: Arc<dyn SpendingSettingsRepositoryTrait>,
    op_lock: Arc<Mutex<()>>,
}

impl SpendingSettingsService {
    pub fn new(repo: Arc<dyn SpendingSettingsRepositoryTrait>) -> Self {
        Self {
            repo,
            op_lock: Arc::new(Mutex::new(())),
        }
    }

    pub async fn get(&self) -> Result<SpendingSettings> {
        let _guard = self.op_lock.lock().await;
        self.read_settings().await
    }

    async fn read_settings(&self) -> Result<SpendingSettings> {
        let enabled = self
            .repo
            .get_setting(SETTING_KEY_ENABLED)
            .await?
            .map(|s| s == "true")
            .unwrap_or(false);

        let account_ids = self
            .repo
            .get_setting(SETTING_KEY_ACCOUNT_IDS)
            .await?
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .unwrap_or_default();

        let excluded_category_ids = self
            .repo
            .get_setting(SETTING_KEY_EXCLUDED_CATEGORY_IDS)
            .await?
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .unwrap_or_default();

        Ok(SpendingSettings {
            enabled,
            account_ids,
            excluded_category_ids,
        })
    }

    pub async fn update(&self, patch: SpendingSettingsUpdate) -> Result<SpendingSettings> {
        let (_, after) = self.update_with_previous(patch).await?;
        Ok(after)
    }

    pub async fn update_with_previous(
        &self,
        patch: SpendingSettingsUpdate,
    ) -> Result<(SpendingSettings, SpendingSettings)> {
        let _guard = self.op_lock.lock().await;
        let before = self.read_settings().await?;
        let mut values = Vec::new();
        if let Some(enabled) = patch.enabled {
            values.push((
                SETTING_KEY_ENABLED.to_string(),
                (if enabled { "true" } else { "false" }).to_string(),
            ));
        }
        if let Some(ids) = patch.account_ids {
            let json = serde_json::to_string(&ids)?;
            values.push((SETTING_KEY_ACCOUNT_IDS.to_string(), json));
        }
        if let Some(mut ids) = patch.excluded_category_ids {
            // Stable payloads keep device-sync diffs deterministic.
            ids.sort();
            ids.dedup();
            let json = serde_json::to_string(&ids)?;
            values.push((SETTING_KEY_EXCLUDED_CATEGORY_IDS.to_string(), json));
        }
        if !values.is_empty() {
            self.repo.set_settings(values).await?;
        }
        let after = self.read_settings().await?;
        Ok((before, after))
    }

    /// Auto-include a new cash or credit card account in the spending-tracked set when
    /// spending is enabled, so entries can be added to it at once. No-op when disabled.
    pub async fn auto_include_account(&self, account_id: &str, account_type: &str) -> Result<()> {
        if !account_supports_purpose(account_type, AccountPurpose::Spending) {
            return Ok(());
        }
        let _guard = self.op_lock.lock().await;
        let mut current = self.read_settings().await?;
        if !current.enabled {
            return Ok(());
        }
        if !current.account_ids.iter().any(|id| id == account_id) {
            current.account_ids.push(account_id.to_string());
            let json = serde_json::to_string(&current.account_ids)?;
            self.repo
                .set_setting(SETTING_KEY_ACCOUNT_IDS, &json)
                .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use async_trait::async_trait;

    use super::*;

    #[derive(Default)]
    struct MemoryRepo(Mutex<HashMap<String, String>>);

    #[async_trait]
    impl SpendingSettingsRepositoryTrait for MemoryRepo {
        async fn get_setting(&self, key: &str) -> Result<Option<String>> {
            Ok(self.0.lock().await.get(key).cloned())
        }
        async fn set_setting(&self, key: &str, value: &str) -> Result<()> {
            self.0.lock().await.insert(key.into(), value.into());
            Ok(())
        }
        async fn set_settings(&self, values: Vec<(String, String)>) -> Result<()> {
            self.0.lock().await.extend(values);
            Ok(())
        }
    }

    async fn tracked_after_new_accounts(enabled: bool) -> Vec<String> {
        let service = SpendingSettingsService::new(Arc::new(MemoryRepo::default()));
        service
            .update(SpendingSettingsUpdate {
                enabled: Some(enabled),
                account_ids: Some(vec!["old".into()]),
                excluded_category_ids: None,
            })
            .await
            .unwrap();
        for (id, account_type) in [
            ("bank", "CASH"),
            ("card", "CREDIT_CARD"),
            ("broker", "SECURITIES"),
            ("bank", "CASH"),
        ] {
            service
                .auto_include_account(id, account_type)
                .await
                .unwrap();
        }
        service.get().await.unwrap().account_ids
    }

    #[tokio::test]
    async fn new_bank_accounts_and_cards_are_tracked_once_spending_is_on() {
        assert_eq!(
            tracked_after_new_accounts(true).await,
            ["old", "bank", "card"]
        );
        assert_eq!(tracked_after_new_accounts(false).await, ["old"]);
    }
}
