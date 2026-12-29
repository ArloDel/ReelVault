use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use sqlx::SqlitePool;

use crate::error::{AppError, AppResult};

pub const METADATA_ENABLED: &str = "metadataEnabled";
pub const TMDB_API_KEY: &str = "tmdbApiKey";
pub const LANGUAGE: &str = "language";
pub const THEME: &str = "theme";
pub const LANDING_PAGE: &str = "landingPage";
pub const SCAN_ON_START: &str = "scanOnStart";
pub const SCAN_ON_RETURN: &str = "scanOnReturn";
pub const PLAYBACK_SPEED: &str = "playbackSpeed";
pub const AUDIO_LANGUAGE: &str = "audioLanguage";
pub const SUBTITLE_LANGUAGE: &str = "subtitleLanguage";
pub const RESUME: &str = "resume";
pub const HARDWARE_DECODING: &str = "hardwareDecoding";
pub const AUTO_NEXT: &str = "autoNext";

/// What the window may see. The TMDB key itself stays in the backend.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub metadata_enabled: bool,
    pub has_tmdb_key: bool,
    /// `id` or `en`.
    pub language: String,
    pub theme: String,
    /// The page the app opens with.
    pub landing_page: String,
    /// Look for new films each time the app starts.
    pub scan_on_start: bool,
    /// Look for new films when a drive is connected again.
    pub scan_on_return: bool,
    pub playback_speed: f64,
    /// A language code, or `file` for the track the file starts with.
    pub audio_language: String,
    /// A language code, `app` for the language of the app, or `off`.
    pub subtitle_language: String,
    /// What Play does with a film that was started: `always` go on, `ask`, or `never`.
    pub resume: String,
    pub hardware_decoding: bool,
    /// Go on with the next episode when one ends.
    pub auto_next: bool,
}

/// `None` when the user never chose.
pub async fn get_setting<T: DeserializeOwned>(
    pool: &SqlitePool,
    key: &str,
) -> AppResult<Option<T>> {
    // The column takes only valid JSON.
    let stored: Option<String> = sqlx::query_scalar("SELECT value FROM setting WHERE key = ?")
        .bind(key)
        .fetch_optional(pool)
        .await?;
    stored
        .map(|text| serde_json::from_str(&text))
        .transpose()
        // Without the cause, which may repeat the value.
        .map_err(|_| AppError::Internal(format!("Setting {key} has an unexpected value")))
}

pub async fn set_setting<T: Serialize>(pool: &SqlitePool, key: &str, value: &T) -> AppResult<()> {
    sqlx::query("INSERT INTO setting (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value")
        .bind(key)
        .bind(serde_json::json!(value).to_string())
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn settings(pool: &SqlitePool) -> AppResult<Settings> {
    Ok(Settings {
        metadata_enabled: get_setting(pool, METADATA_ENABLED).await?.unwrap_or(true),
        has_tmdb_key: get_setting::<String>(pool, TMDB_API_KEY).await?.is_some(),
        language: match get_setting(pool, LANGUAGE).await? {
            Some(language) => language,
            None => windows_language().to_owned(),
        },
        theme: text(pool, THEME, "dark").await?,
        landing_page: text(pool, LANDING_PAGE, "home").await?,
        scan_on_start: get_setting(pool, SCAN_ON_START).await?.unwrap_or(true),
        scan_on_return: get_setting(pool, SCAN_ON_RETURN).await?.unwrap_or(true),
        playback_speed: get_setting(pool, PLAYBACK_SPEED).await?.unwrap_or(1.0),
        audio_language: text(pool, AUDIO_LANGUAGE, "file").await?,
        subtitle_language: text(pool, SUBTITLE_LANGUAGE, "app").await?,
        resume: text(pool, RESUME, "always").await?,
        hardware_decoding: get_setting(pool, HARDWARE_DECODING).await?.unwrap_or(true),
        auto_next: get_setting(pool, AUTO_NEXT).await?.unwrap_or(true),
    })
}

async fn text(pool: &SqlitePool, key: &str, default: &str) -> AppResult<String> {
    Ok(get_setting(pool, key)
        .await?
        .unwrap_or_else(|| default.to_owned()))
}

/// Stores one choice from the window after checking it. `null` goes back to the default.
pub async fn update(pool: &SqlitePool, key: &str, value: Value) -> AppResult<()> {
    let value = match (key, value) {
        (
            METADATA_ENABLED | TMDB_API_KEY | LANGUAGE | THEME | LANDING_PAGE | SCAN_ON_START
            | SCAN_ON_RETURN | PLAYBACK_SPEED | AUDIO_LANGUAGE | SUBTITLE_LANGUAGE | RESUME
            | HARDWARE_DECODING | AUTO_NEXT,
            Value::Null,
        ) => None,
        (
            METADATA_ENABLED | SCAN_ON_START | SCAN_ON_RETURN | HARDWARE_DECODING | AUTO_NEXT,
            value @ Value::Bool(_),
        ) => Some(value),
        (LANGUAGE, Value::String(text)) if ["id", "en"].contains(&&*text) => Some(text.into()),
        (THEME, Value::String(text)) if ["dark", "light"].contains(&&*text) => Some(text.into()),
        (LANDING_PAGE, Value::String(text))
            if ["home", "movies", "watchlist", "favorites"].contains(&&*text) =>
        {
            Some(text.into())
        }
        (PLAYBACK_SPEED, Value::Number(speed))
            if speed.as_f64().is_some_and(|s| (0.25..=4.0).contains(&s)) =>
        {
            Some(speed.into())
        }
        (AUDIO_LANGUAGE, Value::String(text)) if text == "file" || is_language(&text) => {
            Some(text.into())
        }
        (SUBTITLE_LANGUAGE, Value::String(text))
            if ["app", "off"].contains(&&*text) || is_language(&text) =>
        {
            Some(text.into())
        }
        (RESUME, Value::String(text)) if ["always", "ask", "never"].contains(&&*text) => {
            Some(text.into())
        }
        (TMDB_API_KEY, Value::String(text)) if is_key(text.trim()) => Some(text.trim())
            .filter(|key| !key.is_empty())
            .map(Into::into),
        _ => {
            return Err(AppError::Known {
                code: "SETTING_INVALID",
                message: format!("Setting {key} does not take this value"),
            });
        }
    };
    match value {
        Some(value) => set_setting(pool, key, &value).await,
        None => {
            sqlx::query("DELETE FROM setting WHERE key = ?")
                .bind(key)
                .execute(pool)
                .await?;
            Ok(())
        }
    }
}

/// Two letters, such as `en`.
fn is_language(text: &str) -> bool {
    text.len() == 2 && text.chars().all(|c| c.is_ascii_lowercase())
}

/// Letters, digits, and what a TMDB access token has between them.
fn is_key(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// The language Windows shows itself in, as far as the app speaks it.
fn windows_language() -> &'static str {
    const INDONESIAN: u16 = 0x21;
    // SAFETY: takes nothing and only reads a user preference.
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    // The low 10 bits are the language, the rest is the region.
    if id & 0x3ff == INDONESIAN { "id" } else { "en" }
}

pub mod commands {
    use serde_json::Value;
    use sqlx::SqlitePool;
    use tauri::{AppHandle, State};

    use super::Settings;
    use crate::{error::AppResult, metadata};

    #[tauri::command]
    pub async fn get_settings(pool: State<'_, SqlitePool>) -> AppResult<Settings> {
        super::settings(&pool).await
    }

    #[tauri::command]
    pub async fn update_setting(
        app: AppHandle,
        pool: State<'_, SqlitePool>,
        key: String,
        value: Value,
    ) -> AppResult<()> {
        super::update(&pool, &key, value).await?;
        metadata::commands::wake(&app);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::db::test_pool;

    #[tokio::test]
    async fn setting_is_stored_and_replaced() {
        let pool = test_pool().await;
        assert_eq!(get_setting::<bool>(&pool, "x").await.unwrap(), None);
        set_setting(&pool, "x", &true).await.unwrap();
        set_setting(&pool, "x", &false).await.unwrap();
        assert_eq!(get_setting(&pool, "x").await.unwrap(), Some(false));
    }

    #[tokio::test]
    async fn lookups_are_on_until_turned_off() {
        let pool = test_pool().await;
        assert!(settings(&pool).await.unwrap().metadata_enabled);
        update(&pool, METADATA_ENABLED, json!(false)).await.unwrap();
        assert!(!settings(&pool).await.unwrap().metadata_enabled);
    }

    #[tokio::test]
    async fn window_never_sees_the_key() {
        let pool = test_pool().await;
        assert!(!settings(&pool).await.unwrap().has_tmdb_key);
        update(&pool, TMDB_API_KEY, json!("  abc123 \n"))
            .await
            .unwrap();
        let settings = settings(&pool).await.unwrap();
        assert!(settings.has_tmdb_key);
        assert!(!serde_json::to_string(&settings).unwrap().contains("abc123"));
        // A key pasted with spaces around it still works.
        let key: Option<String> = get_setting(&pool, TMDB_API_KEY).await.unwrap();
        assert_eq!(key.unwrap(), "abc123");
    }

    #[tokio::test]
    async fn empty_key_is_removed() {
        let pool = test_pool().await;
        for empty in [json!(""), json!("  "), Value::Null] {
            update(&pool, TMDB_API_KEY, json!("abc123")).await.unwrap();
            update(&pool, TMDB_API_KEY, empty).await.unwrap();
            assert!(!settings(&pool).await.unwrap().has_tmdb_key);
        }
    }

    #[tokio::test]
    async fn bad_values_are_rejected_without_repeating_them() {
        let pool = test_pool().await;
        for (key, value) in [
            (METADATA_ENABLED, json!("yes")),
            (LANGUAGE, json!("fr")),
            (TMDB_API_KEY, json!("se cret")),
            (TMDB_API_KEY, json!(5)),
            ("nonsense", json!(true)),
            (THEME, json!("pink")),
            (LANDING_PAGE, json!("/player")),
            (SCAN_ON_START, json!("no")),
            (PLAYBACK_SPEED, json!(100)),
            (AUDIO_LANGUAGE, json!("en,ja")),
            (AUDIO_LANGUAGE, json!("off")),
            (SUBTITLE_LANGUAGE, json!("file")),
            (RESUME, json!("maybe")),
            (AUTO_NEXT, json!("8")),
        ] {
            let error = update(&pool, key, value).await.unwrap_err();
            assert_eq!(error.code(), "SETTING_INVALID", "{key}");
            assert!(!error.to_string().contains("se cret"));
        }
    }

    #[tokio::test]
    async fn every_choice_is_kept_and_can_go_back_to_its_default() {
        let pool = test_pool().await;
        let all = async || serde_json::to_value(settings(&pool).await.unwrap()).unwrap();
        let before = all().await;
        for (key, default, other) in [
            (THEME, json!("dark"), json!("light")),
            (LANDING_PAGE, json!("home"), json!("favorites")),
            (SCAN_ON_START, json!(true), json!(false)),
            (SCAN_ON_RETURN, json!(true), json!(false)),
            (PLAYBACK_SPEED, json!(1.0), json!(1.25)),
            (AUDIO_LANGUAGE, json!("file"), json!("ja")),
            (SUBTITLE_LANGUAGE, json!("app"), json!("off")),
            (RESUME, json!("always"), json!("ask")),
            (HARDWARE_DECODING, json!(true), json!(false)),
            (AUTO_NEXT, json!(true), json!(false)),
        ] {
            assert_eq!(before[key], default, "{key}");
            update(&pool, key, other.clone()).await.unwrap();
            assert_eq!(all().await[key], other, "{key}");
            update(&pool, key, Value::Null).await.unwrap();
            assert_eq!(all().await, before, "{key}");
        }
    }

    #[tokio::test]
    async fn chosen_language_wins() {
        let pool = test_pool().await;
        assert!(["id", "en"].contains(&&*settings(&pool).await.unwrap().language));
        for language in ["id", "en"] {
            update(&pool, LANGUAGE, json!(language)).await.unwrap();
            assert_eq!(settings(&pool).await.unwrap().language, language);
        }
    }
}
