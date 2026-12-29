use super::*;
use auth::identity;

pub struct Scope {
    pub tx: Tx,
    pub user: auth::Identity,
    pub pid: Uuid,
    role: String,
}
impl Scope {
    pub fn contribute(&self) -> Result<(), Error> {
        if self.role == "reader" || (self.user.project.is_some() && !self.user.write) {
            Err(DENIED)
        } else {
            Ok(())
        }
    }
    pub fn manage(&self) -> Result<(), Error> {
        self.user.session()?;
        if self.role != "maintainer" {
            Err(DENIED)
        } else {
            Ok(())
        }
    }
    pub async fn audit(&mut self, event: Value) -> Result<(), Error> {
        audit(&mut self.tx, self.pid, &self.user.name, event).await
    }
}
pub(crate) async fn audit(tx: &mut Tx, pid: Uuid, actor: &str, event: Value) -> Result<(), Error> {
    sqlx::query("INSERT INTO audit(project_id,actor,event) VALUES($1,$2,$3)")
        .bind(pid)
        .bind(actor)
        .bind(event)
        .execute(&mut **tx)
        .await?;
    Ok(())
}
pub(crate) async fn set_scope(tx: &mut Tx, pid: Uuid) -> Result<(), Error> {
    sqlx::query("SELECT set_config('pmind.project',$1,true)")
        .bind(pid.to_string())
        .execute(&mut **tx)
        .await?;
    Ok(())
}
// Serialize role changes and version transitions within a project only.
async fn locked(
    pool: &PgPool,
    h: &HeaderMap,
    pid: Uuid,
    allow_join: bool,
    lock: bool,
) -> Result<Scope, Error> {
    let mut tx = pool.begin().await?;
    let user = identity(&mut tx, h).await?;
    if user.project.is_some_and(|p| p != pid) {
        return Err(DENIED);
    }
    if lock {
        user.session()?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
            .bind(pid.to_string())
            .execute(&mut *tx)
            .await?;
    }
    let role: Option<String> =
        sqlx::query_scalar("SELECT role FROM members WHERE project_id=$1 AND user_id=$2")
            .bind(pid)
            .bind(user.id)
            .fetch_optional(&mut *tx)
            .await?;
    let role = match role {
        Some(role) => role,
        None if allow_join && user.admin && user.project.is_none() => "none".into(),
        _ => return Err(DENIED),
    };
    set_scope(&mut tx, pid).await?;
    Ok(Scope {
        tx,
        user,
        pid,
        role,
    })
}
pub async fn scope(pool: &PgPool, h: &HeaderMap, pid: Uuid) -> Result<Scope, Error> {
    locked(pool, h, pid, false, false).await
}
pub async fn exclusive(pool: &PgPool, h: &HeaderMap, pid: Uuid) -> Result<Scope, Error> {
    locked(pool, h, pid, false, true).await
}
pub async fn me(State(pool): State<PgPool>, h: HeaderMap) -> Api {
    let mut tx = pool.begin().await?;
    let who = identity(&mut tx, &h).await?;
    who.session()?;
    let rows:Vec<Value>=sqlx::query_scalar("SELECT jsonb_build_object('id',p.id,'name',p.name,'role',coalesce(m.role,'none')) FROM projects p LEFT JOIN members m ON p.id=m.project_id AND m.user_id=$1 WHERE $2 OR m.role IS NOT NULL ORDER BY p.name")
        .bind(who.id).bind(who.admin).fetch_all(&mut *tx).await?;
    Ok(Json(
        json!({"username":who.name,"admin":who.admin,"projects":rows}),
    ))
}
#[derive(Deserialize)]
pub struct Name {
    name: String,
    #[serde(default)]
    write: bool,
}
pub async fn create(State(pool): State<PgPool>, h: HeaderMap, Json(body): Json<Name>) -> Api {
    let mut tx = pool.begin().await?;
    let who = identity(&mut tx, &h).await?;
    who.session()?;
    if !who.admin {
        return Err(DENIED);
    }
    let name = label(&body.name)?;
    let pid: Uuid = sqlx::query_scalar("INSERT INTO projects(name) VALUES($1) RETURNING id")
        .bind(name)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO members VALUES($1,$2,'maintainer')")
        .bind(pid)
        .bind(who.id)
        .execute(&mut *tx)
        .await?;
    set_scope(&mut tx, pid).await?;
    sqlx::query("INSERT INTO audit VALUES($1,$2,$3,now())")
        .bind(pid)
        .bind(who.name)
        .bind(json!({"action":"create_project"}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":pid,"name":name,"role":"maintainer"})))
}
pub async fn members(State(pool): State<PgPool>, h: HeaderMap, Path(pid): Path<Uuid>) -> Api {
    let mut s = scope(&pool, &h, pid).await?;
    s.manage()?;
    let rows:Vec<Value>=sqlx::query_scalar("SELECT jsonb_build_object('username',u.username,'role',m.role) FROM members m JOIN users u ON m.user_id=u.id WHERE project_id=$1 ORDER BY username")
        .bind(pid).fetch_all(&mut *s.tx).await?;
    Ok(Json(Value::Array(rows)))
}
#[derive(Deserialize)]
pub struct Member {
    username: String,
    role: String,
}
pub async fn change_member(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path(pid): Path<Uuid>,
    Json(m): Json<Member>,
) -> Api {
    let mut s = locked(&pool, &h, pid, true, true).await?;
    if !(s.user.admin && m.username == s.user.name && m.role == "maintainer") {
        s.manage()?
    }
    sqlx::query("SELECT pg_advisory_xact_lock(841919)")
        .execute(&mut *s.tx)
        .await?;
    let id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username=$1")
        .bind(&m.username)
        .fetch_one(&mut *s.tx)
        .await?;
    if m.role == "none" {
        sqlx::query("DELETE FROM members WHERE project_id=$1 AND user_id=$2")
            .bind(pid)
            .bind(id)
            .execute(&mut *s.tx)
            .await?;
    } else if matches!(m.role.as_str(), "maintainer" | "reader" | "contributor") {
        sqlx::query("INSERT INTO members VALUES($1,$2,$3) ON CONFLICT(project_id,user_id) DO UPDATE SET role=EXCLUDED.role")
            .bind(pid).bind(id).bind(&m.role).execute(&mut *s.tx).await?;
    } else {
        return Err(bad("角色无效"));
    }
    if !sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT FROM members m JOIN users u ON m.user_id=u.id WHERE m.project_id=$1 AND m.role='maintainer' AND NOT u.disabled)",
    )
    .bind(pid)
    .fetch_one(&mut *s.tx)
    .await?
    {
        return Err(bad("请保留至少一位维护者"));
    }
    s.audit(json!({"member":m.username,"role":m.role})).await?;
    s.tx.commit().await?;
    Ok(Json(json!({})))
}
pub async fn issue(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path(pid): Path<Uuid>,
    Json(n): Json<Name>,
) -> Api {
    let mut s = scope(&pool, &h, pid).await?;
    s.user.session()?;
    if n.write {
        s.contribute()?
    }
    // Serialize issuance with password resets, then check the original session again.
    sqlx::query("SELECT id FROM users WHERE id=$1 AND NOT disabled FOR SHARE")
        .bind(s.user.id)
        .fetch_optional(&mut *s.tx)
        .await?
        .ok_or(LOGIN)?;
    identity(&mut s.tx, &h).await?;
    let result = auth::issue(&mut s.tx, s.user.id, Some(pid), label(&n.name)?, n.write).await?;
    s.audit(json!({"issued":result["id"],"write":n.write}))
        .await?;
    s.tx.commit().await?;
    Ok(Json(result))
}
pub async fn tokens(State(pool): State<PgPool>, h: HeaderMap, Path(pid): Path<Uuid>) -> Api {
    let mut s = scope(&pool, &h, pid).await?;
    s.user.session()?;
    let rows:Vec<Value>=sqlx::query_scalar("SELECT jsonb_build_object('id',id,'name',name,'write',can_write) FROM credentials WHERE project_id=$1 AND user_id=$2 AND expires_at>now()")
        .bind(pid).bind(s.user.id).fetch_all(&mut *s.tx).await?;
    Ok(Json(Value::Array(rows)))
}
pub async fn revoke(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path((pid, id)): Path<(Uuid, Uuid)>,
) -> Api {
    let mut s = scope(&pool, &h, pid).await?;
    s.user.session()?;
    let n = sqlx::query("DELETE FROM credentials WHERE project_id=$1 AND user_id=$2 AND id=$3")
        .bind(pid)
        .bind(s.user.id)
        .bind(id)
        .execute(&mut *s.tx)
        .await?;
    if n.rows_affected() == 0 {
        return Err(MISSING);
    }
    s.audit(json!({"revoked":id})).await?;
    s.tx.commit().await?;
    Ok(Json(json!({})))
}
