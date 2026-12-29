//! Account administration and read-only audit feeds.
use super::*;

pub async fn admin(pool: &PgPool, h: &HeaderMap) -> Result<(Tx, auth::Identity), Error> {
    let mut tx = pool.begin().await?;
    let user = auth::identity(&mut tx, h).await?;
    user.session()?;
    if !user.admin {
        return Err(DENIED);
    }
    Ok((tx, user))
}

pub async fn accounts(State(pool): State<PgPool>, h: HeaderMap) -> Api {
    let (mut tx, _) = admin(&pool, &h).await?;
    let rows:Vec<Value>=sqlx::query_scalar("SELECT jsonb_build_object('id',id,'username',username,'admin',admin,'disabled',disabled) FROM users ORDER BY username")
        .fetch_all(&mut *tx).await?;
    Ok(Json(Value::Array(rows)))
}

pub async fn log(tx: &mut Tx, actor: &str, target: &str, action: &str) -> Result<(), Error> {
    sqlx::query("INSERT INTO account_audit(actor,event) VALUES($1,$2)")
        .bind(actor)
        .bind(json!({"action":action,"username":target}))
        .execute(&mut **tx)
        .await?;
    Ok(())
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
pub enum Change {
    Reset { password: String },
    Disable,
    Enable,
}

pub async fn change(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path(id): Path<Uuid>,
    Json(change): Json<Change>,
) -> Api {
    let (mut tx, actor) = admin(&pool, &h).await?;
    // Keep membership and account status changes consistent across projects.
    sqlx::query("SELECT pg_advisory_xact_lock(841919)")
        .execute(&mut *tx)
        .await?;
    let target: String = sqlx::query_scalar("SELECT username FROM users WHERE id=$1 FOR UPDATE")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    let action = match change {
        Change::Reset { password } => {
            let hash = auth::password(password, None).await?;
            sqlx::query("UPDATE users SET password=$2 WHERE id=$1")
                .bind(id)
                .bind(hash)
                .execute(&mut *tx)
                .await?;
            "reset"
        }
        Change::Disable | Change::Enable => {
            let disable = matches!(change, Change::Disable);
            if disable && id == actor.id {
                return Err(bad("不能禁用自己的账号"));
            }
            if disable && sqlx::query_scalar::<_,bool>(
                "SELECT EXISTS(SELECT FROM members m WHERE m.user_id=$1 AND m.role='maintainer'
                 AND NOT EXISTS(SELECT FROM members other JOIN users u ON u.id=other.user_id
                 WHERE other.project_id=m.project_id AND other.role='maintainer' AND other.user_id<>$1 AND NOT u.disabled))"
            ).bind(id).fetch_one(&mut *tx).await? {
                return Err(bad("该用户是某个项目唯一可用的维护者，请先安排其他维护者"))
            }
            sqlx::query("UPDATE users SET disabled=$2 WHERE id=$1")
                .bind(id)
                .bind(disable)
                .execute(&mut *tx)
                .await?;
            if disable { "disable" } else { "enable" }
        }
    };
    if action != "enable" {
        sqlx::query("DELETE FROM credentials WHERE user_id=$1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    log(&mut tx, &actor.name, &target, action).await?;
    tx.commit().await?;
    Ok(Json(json!({"ok":true})))
}

#[derive(Deserialize)]
pub struct Page {
    #[serde(default)]
    offset: u32,
    actor: Option<String>,
}

pub async fn project_log(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path(pid): Path<Uuid>,
    Query(page): Query<Page>,
) -> Api {
    let mut scope = projects::scope(&pool, &h, pid).await?;
    scope.manage()?;
    feed(&mut scope.tx, Some(pid), page).await
}
pub async fn account_log(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Query(page): Query<Page>,
) -> Api {
    let (mut tx, _) = admin(&pool, &h).await?;
    feed(&mut tx, None, page).await
}
async fn feed(tx: &mut Tx, pid: Option<Uuid>, page: Page) -> Api {
    let source = if pid.is_some() {
        "audit WHERE project_id=$1"
    } else {
        "account_audit WHERE $1::uuid IS NULL"
    };
    let stmt=format!("SELECT jsonb_build_object('actor',actor,'event',event,'created_at',created_at)
         FROM {source} AND ($2::text IS NULL OR actor=$2) ORDER BY created_at DESC,event DESC LIMIT 51 OFFSET $3");
    let mut entries: Vec<Value> = sqlx::query_scalar(&stmt)
        .bind(pid)
        .bind(page.actor.as_deref().map(label).transpose()?)
        .bind(i64::from(page.offset))
        .fetch_all(&mut **tx)
        .await?;
    let more = entries.len() > 50;
    entries.truncate(50);
    Ok(Json(json!({"entries":entries,"more":more})))
}
