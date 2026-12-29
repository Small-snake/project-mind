use super::*;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::sync::LazyLock;
use tokio::sync::Semaphore;

static HASH_SLOTS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(4)));

#[derive(Deserialize)]
pub struct Account {
    username: String,
    password: String,
    secret: Option<String>,
}

pub struct Identity {
    pub id: Uuid,
    pub name: String,
    pub admin: bool,
    pub project: Option<Uuid>,
    pub write: bool,
}
impl Identity {
    pub fn session(&self) -> Result<(), Error> {
        if self.project.is_some() {
            Err(DENIED)
        } else {
            Ok(())
        }
    }
}

fn token_hash(h: &HeaderMap) -> Result<Vec<u8>, Error> {
    let token = h
        .get(header::AUTHORIZATION)
        .and_then(|s| s.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .ok_or(LOGIN)?;
    Ok(Sha256::digest(token.as_bytes()).to_vec())
}
pub async fn identity(tx: &mut Tx, h: &HeaderMap) -> Result<Identity, Error> {
    let (id,name,admin,project,write)=sqlx::query_as("SELECT u.id,u.username,u.admin,c.project_id,c.can_write FROM credentials c JOIN users u ON c.user_id=u.id WHERE digest=$1 AND expires_at>now() AND NOT u.disabled")
        .bind(token_hash(h)?).fetch_optional(&mut **tx).await?.ok_or(LOGIN)?;
    Ok(Identity {
        id,
        name,
        admin,
        project,
        write,
    })
}
pub async fn issue(
    tx: &mut Tx,
    user: Uuid,
    project: Option<Uuid>,
    name: &str,
    write: bool,
) -> Result<Value, Error> {
    let token = format!("pm_{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let id:Uuid=sqlx::query_scalar("INSERT INTO credentials(user_id,project_id,name,can_write,digest,expires_at) VALUES($1,$2,$3,$4,$5,now()+CASE WHEN $2 IS NULL THEN interval '12 hours' ELSE interval '90 days' END) RETURNING id")
        .bind(user).bind(project).bind(name).bind(write).bind(Sha256::digest(token.as_bytes()).to_vec()).fetch_one(&mut **tx).await?;
    Ok(json!({"id":id,"token":token}))
}
pub(super) async fn password(plain: String, stored: Option<String>) -> Result<String, Error> {
    if plain.len() > 512 || plain.chars().count() < 8 {
        return Err(bad("密码至少需要 8 个字符，最多 512 字节"));
    }
    let permit = HASH_SLOTS
        .clone()
        .try_acquire_owned()
        .map_err(|_| Error(StatusCode::TOO_MANY_REQUESTS, "请稍后重试"))?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let engine = Argon2::default();
        if let Some(hash) = stored {
            let parsed = PasswordHash::new(&hash).map_err(|_| INTERNAL)?;
            engine
                .verify_password(plain.as_bytes(), &parsed)
                .map_err(|_| LOGIN)?;
            Ok(hash)
        } else {
            let salt = SaltString::encode_b64(Uuid::new_v4().as_bytes()).map_err(|_| INTERNAL)?;
            Ok(engine
                .hash_password(plain.as_bytes(), &salt)
                .map_err(|_| INTERNAL)?
                .to_string())
        }
    })
    .await
    .map_err(|_| INTERNAL)?
}
pub async fn status(State(pool): State<PgPool>) -> Api {
    let initialized: bool = sqlx::query_scalar("SELECT EXISTS(SELECT FROM users)")
        .fetch_one(&pool)
        .await?;
    Ok(Json(json!({"initialized":initialized})))
}
async fn insert(tx: &mut Tx, a: Account, admin: bool) -> Result<Uuid, Error> {
    let name = label(&a.username)?;
    let hash = password(a.password, None).await?;
    Ok(sqlx::query_scalar(
        "INSERT INTO users(username,password,admin) VALUES($1,$2,$3) RETURNING id",
    )
    .bind(name)
    .bind(hash)
    .bind(admin)
    .fetch_one(&mut **tx)
    .await?)
}
pub async fn setup(State(pool): State<PgPool>, Json(a): Json<Account>) -> Api {
    let secret = std::env::var("PMIND_SETUP_SECRET").map_err(|_| INTERNAL)?;
    if secret.len() < 24 || a.secret.as_deref() != Some(&secret) {
        return Err(DENIED);
    }
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(841918)")
        .execute(&mut *tx)
        .await?;
    if sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT FROM users)")
        .fetch_one(&mut *tx)
        .await?
    {
        return Err(DENIED);
    }
    let id = insert(&mut tx, a, true).await?;
    let result = issue(&mut tx, id, None, "web", false).await?;
    tx.commit().await?;
    Ok(Json(result))
}
pub async fn login(State(pool): State<PgPool>, Json(a): Json<Account>) -> Api {
    let (id, hash): (Uuid, String) =
        sqlx::query_as("SELECT id,password FROM users WHERE username=$1 AND NOT disabled")
            .bind(a.username.trim())
            .fetch_optional(&pool)
            .await?
            .ok_or(LOGIN)?;
    let verified = password(a.password, Some(hash)).await?;
    let mut tx = pool.begin().await?;
    // A reset or disable may have completed during password verification.
    sqlx::query("SELECT id FROM users WHERE id=$1 AND password=$2 AND NOT disabled FOR SHARE")
        .bind(id)
        .bind(verified)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(LOGIN)?;
    sqlx::query("DELETE FROM credentials WHERE user_id=$1 AND expires_at<=now()")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let result = issue(&mut tx, id, None, "web", false).await?;
    tx.commit().await?;
    Ok(Json(result))
}
pub async fn logout(State(pool): State<PgPool>, h: HeaderMap) -> Api {
    let mut tx = pool.begin().await?;
    // Only the request that actually removed a project token emits an event.
    let removed: Option<(Uuid, Option<Uuid>, String)> = sqlx::query_as(
        "DELETE FROM credentials c USING users u WHERE c.digest=$1 AND c.user_id=u.id
         RETURNING c.id,c.project_id,u.username",
    )
    .bind(token_hash(&h)?)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((id, Some(pid), actor)) = removed {
        projects::set_scope(&mut tx, pid).await?;
        projects::audit(&mut tx, pid, &actor, json!({"revoked":id})).await?;
    }
    tx.commit().await?;
    Ok(Json(json!({})))
}
pub async fn create_user(State(pool): State<PgPool>, h: HeaderMap, Json(a): Json<Account>) -> Api {
    let mut tx = pool.begin().await?;
    let who = identity(&mut tx, &h).await?;
    who.session()?;
    if !who.admin {
        return Err(DENIED);
    }
    let username = a.username.trim().to_owned();
    insert(&mut tx, a, false).await?;
    team::log(&mut tx, &who.name, &username, "create_user").await?;
    tx.commit().await?;
    Ok(Json(json!({})))
}
