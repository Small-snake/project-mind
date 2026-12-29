use super::*;
use projects::{exclusive, scope};

#[derive(Deserialize)]
pub struct Capture {
    pub text: String,
    pub source: Option<String>,
    pub category: Option<String>,
}
pub async fn record(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path(pid): Path<Uuid>,
    Json(input): Json<Capture>,
) -> Api {
    let mut s = scope(&pool, &h, pid).await?;
    s.contribute()?;
    if input.text.trim().is_empty() || input.text.len() > 65536 || input.text.contains('\0') {
        return Err(bad("原文不能为空或超过 64 KiB"));
    }
    let source = label(input.source.as_deref().unwrap_or("手动记录"))?;
    let row = documents::insert(&mut s, &input.text, source, input.category.as_deref()).await?;
    s.audit(json!({"action":"record","record":row["id"]}))
        .await?;
    s.tx.commit().await?;
    Ok(Json(row))
}
pub async fn source(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path((pid, id)): Path<(Uuid, Uuid)>,
) -> Api {
    let mut s = scope(&pool, &h, pid).await?;
    let row: Value = sqlx::query_scalar(
        "SELECT to_jsonb(r)-'project_id' FROM records r WHERE project_id=$1 AND id=$2",
    )
    .bind(pid)
    .bind(id)
    .fetch_one(&mut *s.tx)
    .await?;
    Ok(Json(row))
}
// One evidence renderer for creation, search, and history. RLS also applies to the join.
pub(crate) const VERSION: &str =
    "SELECT (to_jsonb(v)-'project_id') || jsonb_build_object('conflict',
 v.state='pending' AND EXISTS(SELECT FROM versions other WHERE other.project_id=v.project_id
 AND other.title=v.title AND other.state IN ('active','pending') AND other.body<>v.body),
 'evidence',
 (SELECT jsonb_agg(to_jsonb(r)-'project_id' ORDER BY e.position)
  FROM evidence e JOIN records r ON (r.project_id,r.id)=(e.project_id,e.record_id)
  WHERE (e.project_id,e.version_id)=(v.project_id,v.id))) FROM versions v WHERE v.project_id=$1";
#[derive(Deserialize)]
pub struct History {
    pub title: String,
}
pub async fn history(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path(pid): Path<Uuid>,
    Query(q): Query<History>,
) -> Api {
    let mut s = scope(&pool, &h, pid).await?;
    let sql = format!("{VERSION} AND v.title=$2 ORDER BY v.created_at DESC");
    let rows: Vec<Value> = sqlx::query_scalar(&sql)
        .bind(pid)
        .bind(label(&q.title)?)
        .fetch_all(&mut *s.tx)
        .await?;
    Ok(Json(Value::Array(rows)))
}
#[derive(Deserialize)]
pub struct Proposal {
    title: String,
    body: String,
    record_ids: Vec<Uuid>,
    #[serde(default)]
    publish: bool,
}
pub async fn propose(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path(pid): Path<Uuid>,
    Json(p): Json<Proposal>,
) -> Api {
    let mut s = exclusive(&pool, &h, pid).await?;
    s.contribute()?;
    if p.publish {
        s.manage()?
    }
    if !(1..=10).contains(&p.record_ids.len()) || p.body.trim().is_empty() || p.body.len() > 8192 {
        return Err(bad("请填写规则正文并关联 1 至 10 条原文"));
    }
    let state = if p.publish { "active" } else { "pending" };
    let id:Uuid=sqlx::query_scalar("INSERT INTO versions(project_id,title,body,author,state) VALUES($1,$2,$3,$4,$5) RETURNING id")
        .bind(pid).bind(label(&p.title)?).bind(&p.body).bind(&s.user.name).bind(state).fetch_one(&mut *s.tx).await?;
    for (pos, record) in p.record_ids.iter().enumerate() {
        sqlx::query("INSERT INTO evidence VALUES($1,$2,$3,$4)")
            .bind(pid)
            .bind(id)
            .bind(record)
            .bind(pos as i32)
            .execute(&mut *s.tx)
            .await?;
    }
    s.audit(json!({"version":id,"state":state})).await?;
    let sql = format!("{VERSION} AND v.id=$2");
    let row: Value = sqlx::query_scalar(&sql)
        .bind(pid)
        .bind(id)
        .fetch_one(&mut *s.tx)
        .await?;
    s.tx.commit().await?;
    Ok(Json(row))
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum Decision {
    Approve {
        // Explicit null means the reviewer saw no active version. A missing
        // field must not let an outdated client approve a stale comparison.
        #[serde(deserialize_with = "Option::deserialize")]
        expected_active_id: Option<Uuid>,
    },
    Split {
        title: String,
    },
    Reject,
}
pub async fn decide(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path((pid, id)): Path<(Uuid, Uuid)>,
    Json(d): Json<Decision>,
) -> Api {
    let mut s = exclusive(&pool, &h, pid).await?;
    s.manage()?;
    let title: String = sqlx::query_scalar(
        "SELECT title FROM versions WHERE project_id=$1 AND id=$2 AND state='pending' FOR UPDATE",
    )
    .bind(pid)
    .bind(id)
    .fetch_one(&mut *s.tx)
    .await?;
    let (action, target) = match &d {
        Decision::Approve { expected_active_id } => {
            // exclusive() serializes publication and review in this project.
            let active: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM versions WHERE project_id=$1 AND title=$2 AND state='active' FOR UPDATE",
            ).bind(pid).bind(&title).fetch_optional(&mut *s.tx).await?;
            if active != *expected_active_id {
                return Err(Error(
                    StatusCode::CONFLICT,
                    "生效版本已变化，请重新核对后再批准",
                ));
            }
            if let Some(previous) = active {
                sqlx::query("UPDATE versions SET state='superseded' WHERE project_id=$1 AND id=$2")
                    .bind(pid)
                    .bind(previous)
                    .execute(&mut *s.tx)
                    .await?;
            }
            ("approve", title.as_str())
        }
        Decision::Split { title: new_title } => {
            let target = label(new_title)?;
            if target == title {
                return Err(bad("请指定不同的规则名称"));
            }
            ("split", target)
        }
        Decision::Reject => ("reject", title.as_str()),
    };
    // PostgreSQL UPDATE OF title fires even if assigned the old value. Only
    // a split changes the indexed text and needs to enqueue a new embedding.
    if target != title {
        sqlx::query("UPDATE versions SET state='active',title=$3 WHERE project_id=$1 AND id=$2")
            .bind(pid)
            .bind(id)
            .bind(target)
            .execute(&mut *s.tx)
            .await?;
    } else {
        let state = if matches!(d, Decision::Reject) {
            "rejected"
        } else {
            "active"
        };
        sqlx::query("UPDATE versions SET state=$3 WHERE project_id=$1 AND id=$2")
            .bind(pid)
            .bind(id)
            .bind(state)
            .execute(&mut *s.tx)
            .await?;
    }
    s.audit(json!({"version":id,"decision":action,"from":title,"target":target}))
        .await?;
    s.tx.commit().await?;
    Ok(Json(json!({})))
}
