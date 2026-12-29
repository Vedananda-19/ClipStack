use crate::model::Kind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SensitiveMode {
    /// Never store detected secrets.
    Exclude,
    /// Store encrypted on this device only.
    Local,
}

/// Every field has a default, so old settings keep working when fields are added.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub paused: bool,
    pub capture_images: bool,
    pub capture_files: bool,
    pub max_text_kb: u64,
    pub max_image_mb: u64,
    pub excluded_apps: Vec<String>,

    pub max_entries: u64,
    /// 0 keeps entries forever.
    pub max_age_days: u64,

    pub sensitive_mode: SensitiveMode,
    /// 0 never expires.
    pub sensitive_expire_minutes: u64,
    pub detect_passwords: bool,

    pub hotkey_history: String,
    pub hotkey_quick: String,
    pub hotkey_snippets: String,

    pub theme: String,
    pub auto_paste: bool,
    pub launch_at_login: bool,
    pub text_expansion: bool,

    pub sync_enabled: bool,
    pub sync_text: bool,
    pub sync_links: bool,
    pub sync_code: bool,
    pub sync_images: bool,
    pub sync_snippets: bool,
    pub sync_collections: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            paused: false,
            capture_images: true,
            capture_files: true,
            max_text_kb: 5 * 1024,
            max_image_mb: 20,
            excluded_apps: ["KeePass", "KeePassXC", "1Password", "Bitwarden"].map(String::from).to_vec(),
            max_entries: 50_000,
            max_age_days: 0,
            sensitive_mode: SensitiveMode::Local,
            sensitive_expire_minutes: 60,
            detect_passwords: true,
            hotkey_history: "Ctrl+Shift+V".into(),
            hotkey_quick: "Ctrl+Shift+Space".into(),
            hotkey_snippets: String::new(),
            theme: "system".into(),
            auto_paste: false,
            launch_at_login: false,
            text_expansion: false,
            sync_enabled: false,
            sync_text: true,
            sync_links: true,
            sync_code: true,
            sync_images: false,
            sync_snippets: true,
            sync_collections: true,
        }
    }
}

impl Settings {
    pub fn normalized(mut self) -> Self {
        self.max_text_kb = self.max_text_kb.clamp(16, 50 * 1024);
        self.max_image_mb = self.max_image_mb.clamp(1, 100);
        self.max_entries = self.max_entries.clamp(100, 500_000);
        self.max_age_days = self.max_age_days.min(3650);
        self.sensitive_expire_minutes = self.sensitive_expire_minutes.min(60 * 24 * 365);
        self.excluded_apps = self.excluded_apps.iter().map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
        if !["system", "light", "dark"].contains(&self.theme.as_str()) {
            self.theme = "system".into();
        }
        self
    }

    pub fn syncs_kind(&self, kind: Kind) -> bool {
        self.sync_enabled
            && match kind {
                Kind::Text | Kind::Rich | Kind::Email | Kind::Phone | Kind::Color => self.sync_text,
                Kind::Url => self.sync_links,
                Kind::Code | Kind::Json | Kind::Sql | Kind::Command => self.sync_code,
                Kind::Image => self.sync_images,
                Kind::Files => false,
            }
    }

    pub fn excludes_app(&self, name: &str, path: &str) -> bool {
        let stem = path.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
        let stem = stem.strip_suffix(".exe").unwrap_or(&stem);
        let name = name.to_lowercase();
        self.excluded_apps.iter().any(|a| {
            let a = a.to_lowercase();
            let a = a.strip_suffix(".exe").unwrap_or(&a);
            a == name || a == stem
        })
    }
}
