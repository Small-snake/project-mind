//! Only the deployment administrator may change where project materials are sent.
use super::*;
use axum::Extension;
use chat::Chat;
use serde::Serialize;
use std::{
    collections::BTreeSet,
    env, fs,
    path::PathBuf,
    sync::{Arc, RwLock},
};
use tempfile::NamedTempFile;

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub base_url: String,
    pub model: String,
    // Missing preserves the existing key. An explicit empty value removes it.
    pub key: Option<String>,
    pub projects: BTreeSet<Uuid>,
}

struct Config {
    settings: Settings,
    chat: Option<Arc<Chat>>,
    file: Option<PathBuf>,
}

impl Config {
    fn editable_file(&self) -> Result<&PathBuf, Error> {
        self.file
            .as_ref()
            .ok_or(Error(StatusCode::FORBIDDEN, "模型由部署配置管理"))
    }

    fn resolve_key(&self, base: &str, key: Option<String>) -> Result<Option<String>, Error> {
        if key.is_some() {
            return Ok(key);
        }
        if base != self.settings.base_url
            && self.settings.key.as_ref().is_some_and(|k| !k.is_empty())
        {
            return Err(bad("更换地址时请重新填写或明确清除密钥"));
        }
        Ok(self.settings.key.clone())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Discovery {
    base_url: String,
    key: Option<String>,
}

pub async fn models(
    State(pool): State<PgPool>,
    Extension(provider): Extension<Provider>,
    h: HeaderMap,
    Json(input): Json<Discovery>,
) -> Api {
    admin(&pool, &h).await?.rollback().await?;
    let base = input.base_url.trim();
    let key = {
        let config = provider.0.read().map_err(|_| INTERNAL)?;
        config.editable_file()?;
        config.resolve_key(base, input.key)?.unwrap_or_default()
    };
    let models = chat::list_models(base, &key).await?;
    Ok(Json(json!({"models": models})))
}

#[derive(Clone)]
pub struct Provider(Arc<RwLock<Config>>);

impl Provider {
    pub fn configure() -> Self {
        let get = |key| env::var(key).unwrap_or_default();
        let list = get("PMIND_CHAT_PROJECTS");
        let (settings, file) = if list.trim().is_empty() {
            let path = env::var_os("PMIND_SETTINGS_DIR")
                .filter(|s| !s.is_empty())
                .map(|s| PathBuf::from(s).join("chat.json"));
            let saved = match path.as_ref().map(fs::read) {
                Some(Ok(bytes)) => {
                    serde_json::from_slice(&bytes).expect("invalid chat settings file")
                }
                Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => {
                    panic!("cannot read chat settings")
                }
                _ => Settings::default(),
            };
            (saved, path)
        } else {
            let projects = list
                .split(',')
                .map(|s| {
                    s.trim()
                        .parse()
                        .expect("PMIND_CHAT_PROJECTS requires explicit project UUIDs")
                })
                .collect();
            (
                Settings {
                    base_url: get("PMIND_CHAT_BASE_URL"),
                    model: get("PMIND_CHAT_MODEL"),
                    key: env::var("PMIND_CHAT_KEY").ok(),
                    projects,
                },
                None,
            )
        };
        let chat = Chat::build(&settings).expect("invalid chat configuration");
        Self(Arc::new(RwLock::new(Config {
            settings,
            chat,
            file,
        })))
    }
    pub fn get(&self, pid: Uuid) -> Option<Arc<Chat>> {
        let state = self.0.read().ok()?;
        if !state.settings.projects.contains(&pid) {
            return None;
        }
        state.chat.clone()
    }
}

async fn admin(pool: &PgPool, h: &HeaderMap) -> Result<Tx, Error> {
    let mut tx = pool.begin().await?;
    let user = auth::identity(&mut tx, h).await?;
    user.session()?;
    if !user.admin {
        return Err(DENIED);
    }
    Ok(tx)
}

pub async fn get(
    State(pool): State<PgPool>,
    Extension(provider): Extension<Provider>,
    h: HeaderMap,
) -> Api {
    admin(&pool, &h).await?.rollback().await?;
    let config = provider.0.read().map_err(|_| INTERNAL)?;
    let s = &config.settings;
    Ok(Json(
        json!({"base_url":s.base_url,"model":s.model,"projects":s.projects,
        "has_key":s.key.as_ref().is_some_and(|k|!k.is_empty()),"managed":config.file.is_none()}),
    ))
}

pub async fn save(
    State(pool): State<PgPool>,
    Extension(provider): Extension<Provider>,
    h: HeaderMap,
    Json(mut s): Json<Settings>,
) -> Api {
    let mut tx = admin(&pool, &h).await?;
    let ids: Vec<_> = s.projects.iter().copied().collect();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM projects WHERE id=ANY($1)")
        .bind(&ids)
        .fetch_one(&mut *tx)
        .await?;
    if count as usize != ids.len() {
        return Err(bad("请重新选择项目"));
    }
    tx.rollback().await?;
    s.base_url = s.base_url.trim().to_owned();
    s.model = s.model.trim().to_owned();
    tokio::task::spawn_blocking(move || {
        let mut config = provider.0.write().map_err(|_| INTERNAL)?;
        let file = config.editable_file()?;
        s.key = config.resolve_key(&s.base_url, s.key)?;
        let chat = Chat::build(&s)?;
        let mut tmp =
            NamedTempFile::new_in(file.parent().ok_or(INTERNAL)?).map_err(|_| INTERNAL)?;
        serde_json::to_writer(tmp.as_file_mut(), &s).map_err(|_| INTERNAL)?;
        tmp.as_file().sync_all().map_err(|_| INTERNAL)?;
        tmp.persist(file).map_err(|_| INTERNAL)?;
        config.settings = s;
        config.chat = chat;
        Ok(Json(json!({"saved":true})))
    })
    .await
    .map_err(|_| INTERNAL)?
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Probe {
    base_url: String,
    model: String,
    key: Option<String>,
}
pub async fn test(
    State(pool): State<PgPool>,
    Extension(provider): Extension<Provider>,
    h: HeaderMap,
    Json(input): Json<Probe>,
) -> Api {
    admin(&pool, &h).await?.rollback().await?;
    let base = input.base_url.trim();
    let key = {
        let config = provider.0.read().map_err(|_| INTERNAL)?;
        if config.file.is_none()
            && (base != config.settings.base_url
                || input.model != config.settings.model
                || input.key.is_some())
        {
            return Err(DENIED);
        }
        config.resolve_key(base, input.key)?.unwrap_or_default()
    };
    let start = std::time::Instant::now();
    Chat::probe(base, &input.model, key).await?;
    Ok(Json(
        json!({"ok":true,"elapsed_ms":start.elapsed().as_millis()}),
    ))
}
