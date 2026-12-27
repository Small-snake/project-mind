use super::*;
use projects::{exclusive, scope};

#[derive(Deserialize)]
pub struct Capture {
    text: String,
    source: Option<String>,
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
    let row:Value=sqlx::query_scalar("INSERT INTO records(project_id,text,source,author) VALUES($1,$2,$3,$4) RETURNING to_jsonb(records)-'project_id'")
        .bind(pid).bind(input.text).bind(source).bind(&s.user.name).fetch_one(&mut *s.tx).await?;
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
const VERSION: &str = "SELECT (to_jsonb(v)-'project_id') || jsonb_build_object('evidence',
 (SELECT jsonb_agg(to_jsonb(r)-'project_id' ORDER BY e.position)
  FROM evidence e JOIN records r ON (r.project_id,r.id)=(e.project_id,e.record_id)
  WHERE (e.project_id,e.version_id)=(v.project_id,v.id))) FROM versions v WHERE v.project_id=$1";
#[derive(Deserialize)]
pub struct Search {
    #[serde(default)]
    q: String,
    #[serde(default)]
    offset: u32,
    state: Option<String>,
}
pub async fn search(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path(pid): Path<Uuid>,
    Query(query): Query<Search>,
) -> Api {
    let mut s = scope(&pool, &h, pid).await?;
    if query.q.len() > 512 {
        return Err(bad("搜索词过长"));
    }
    let literal = query
        .q
        .replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_");
    let pattern = format!("%{literal}%");
    let pending = match query.state.as_deref() {
        None => false,
        Some("pending") => true,
        _ => return Err(bad("无效的筛选条件")),
    };
    let offset = i64::from(query.offset);
    let mut records: Vec<Value> = if pending {
        vec![]
    } else {
        sqlx::query_scalar("SELECT to_jsonb(r)-'project_id' FROM records r
        WHERE project_id=$1 AND lower(text) LIKE lower($2) ESCAPE '!' ORDER BY created_at DESC,id LIMIT 51 OFFSET $3")
        .bind(pid).bind(&pattern).bind(offset).fetch_all(&mut *s.tx).await?
    };
    let sql=format!("{VERSION} AND v.state IN ('active','pending') AND (NOT $3 OR v.state='pending') AND
        (lower(v.title) LIKE lower($2) ESCAPE '!' OR lower(v.body) LIKE lower($2) ESCAPE '!' OR EXISTS(
        SELECT FROM evidence e JOIN records r ON (r.project_id,r.id)=(e.project_id,e.record_id)
        WHERE (e.project_id,e.version_id)=(v.project_id,v.id) AND lower(r.text) LIKE lower($2) ESCAPE '!'))
        ORDER BY v.created_at DESC,v.id LIMIT 51 OFFSET $4");
    let mut versions: Vec<Value> = sqlx::query_scalar(&sql)
        .bind(pid)
        .bind(pattern)
        .bind(pending)
        .bind(offset)
        .fetch_all(&mut *s.tx)
        .await?;
    let more = records.len() > 50 || versions.len() > 50;
    records.truncate(50);
    versions.truncate(50);
    Ok(Json(
        json!({"records":records,"versions":versions,"more":more}),
    ))
}
#[derive(Deserialize)]
pub struct History {
    title: String,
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
pub struct Decision {
    action: String,
    title: Option<String>,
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
    let mut target = title.as_str();
    let state = match d.action.as_str() {
        "approve" => {
            sqlx::query("UPDATE versions SET state='superseded' WHERE project_id=$1 AND title=$2 AND state='active'")
                .bind(pid).bind(&title).execute(&mut *s.tx).await?;
            "active"
        }
        "split" => {
            target = label(d.title.as_deref().unwrap_or(""))?;
            if target == title {
                return Err(bad("请指定不同的规则名称"));
            }
            "active"
        }
        "reject" => "rejected",
        _ => return Err(bad("无效的审核操作")),
    };
    sqlx::query("UPDATE versions SET state=$3,title=$4 WHERE project_id=$1 AND id=$2")
        .bind(pid)
        .bind(id)
        .bind(state)
        .bind(target)
        .execute(&mut *s.tx)
        .await?;
    s.audit(json!({"version":id,"decision":d.action,"from":title,"target":target}))
        .await?;
    s.tx.commit().await?;
    Ok(Json(json!({})))
}
