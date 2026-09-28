//! Desktop settings contract (A11): the Windows app persists the
//! quality-profile selection to a JSON settings file, and the broker
//! consumes the SAME file at startup (`--settings-file <path>`), so a
//! Settings toggle genuinely switches provider / model / tokenizer /
//! protected-span codec on broker restart — not just a UI label.
//!
//! File shape (unknown keys tolerated for forward compatibility):
//! ```json
//! { "qualityProfile": "default" | "quality",
//!   "qualityModelDir": "optional override, absolute path" }
//! ```

use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileSelection {
    /// OPUS-MT (Marian) int8 — DEFAULT profile.
    Default,
    /// MADLAD-400-3B — QUALITY profile; model dir resolved from
    /// settings override or the repo layout default.
    Quality { model_dir: String },
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("bad settings json: {0}")]
    BadJson(String),
}

/// Default MADLAD CT2 model location: repo layout first, installed
/// layout (models\madlad400-3b-ct2 next to the exe) second.
pub fn default_quality_model_dir() -> Option<String> {
    if let Some(root) = std::env::current_exe()
        .ok()
        .and_then(|p| p.ancestors().nth(3).map(|a| a.to_path_buf()))
    {
        let dir = root.join("runtime-data/models/madlad400-3b-ct2");
        if dir.exists() {
            return dir.to_str().map(str::to_string);
        }
    }
    let installed = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))?
        .join("models/madlad400-3b-ct2");
    installed.to_str().map(str::to_string)
}

/// Read the profile selection from a settings file. A missing file or
/// missing key means DEFAULT (first-run behavior).
pub fn resolve_profile(path: &Path) -> Result<ProfileSelection, SettingsError> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ProfileSelection::Default)
        }
        Err(e) => return Err(e.into()),
    };
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| SettingsError::BadJson(e.to_string()))?;
    match v.get("qualityProfile").and_then(|p| p.as_str()) {
        Some("quality") => {
            let model_dir = v
                .get("qualityModelDir")
                .and_then(|d| d.as_str())
                .map(str::to_string)
                .or_else(default_quality_model_dir)
                .ok_or_else(|| SettingsError::BadJson(
                    "quality profile selected but model dir unresolved".into(),
                ))?;
            Ok(ProfileSelection::Quality { model_dir })
        }
        _ => Ok(ProfileSelection::Default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_temp(content: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ambient-settings-test-{}-{n}",
            std::process::id(),
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("settings.json");
        std::fs::write(&p, content).unwrap();
        p
    }

    #[test]
    fn missing_file_means_default() {
        let sel = resolve_profile(Path::new("Z:/ambient/nope/settings.json")).unwrap();
        assert_eq!(sel, ProfileSelection::Default);
    }

    #[test]
    fn quality_selection_resolves_model_dir() {
        let p = write_temp(r#"{"qualityProfile":"quality","qualityModelDir":"D:/models/madlad"}"#);
        let sel = resolve_profile(&p).unwrap();
        assert_eq!(
            sel,
            ProfileSelection::Quality {
                model_dir: "D:/models/madlad".into()
            }
        );
    }

    #[test]
    fn unknown_keys_tolerated_and_default_stays_default() {
        let p = write_temp(r#"{"qualityProfile":"default","futureKey":42}"#);
        assert_eq!(resolve_profile(&p).unwrap(), ProfileSelection::Default);
    }

    #[test]
    fn bad_json_is_typed_error() {
        let p = write_temp("{not json");
        assert!(matches!(
            resolve_profile(&p),
            Err(SettingsError::BadJson(_))
        ));
    }
}
