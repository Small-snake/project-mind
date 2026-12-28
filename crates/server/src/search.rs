use super::*;
use axum::Extension;
use embedding::Provider;
use knowledge::VERSION;
use projects::scope;

#[derive(Deserialize)]
pub struct Search {
    #[serde(default)]
    q: String,
    #[serde(default)]
    offset: u32,
    state: Option<String>,
    mode: Option<String>,
}
type Page = (Vec<Value>, Vec<Value>);

#[derive(serde::Serialize)]
struct Matches {
    records: Vec<Value>,
    versions: Vec<Value>,
    more: bool,
    search_mode: &'static str,
    semantic_status: &'static str,
    chat_enabled: bool,
}

pub async fn search(
    State(pool): State<PgPool>,
    Extension(provider): Extension<Provider>,
    Extension(chat): Extension<chat::Provider>,
    h: HeaderMap,
    Path(pid): Path<Uuid>,
    Query(query): Query<Search>,
) -> Api {
    let mut result = retrieve(&pool, provider, &h, pid, query).await?;
    result.chat_enabled = chat.is_some_and(|c| c.enabled(pid));
    Ok(Json(json!(result)))
}

pub async fn for_question(
    pool: &PgPool,
    provider: Provider,
    h: &HeaderMap,
    pid: Uuid,
    q: String,
) -> Result<Page, Error> {
    let page = retrieve(
        pool,
        provider,
        h,
        pid,
        Search {
            q,
            offset: 0,
            state: None,
            mode: None,
        },
    )
    .await?;
    Ok((page.records, page.versions))
}

async fn retrieve(
    pool: &PgPool,
    provider: Provider,
    h: &HeaderMap,
    pid: Uuid,
    query: Search,
) -> Result<Matches, Error> {
    if query.q.len() > 512 || query.q.contains('\0') {
        return Err(bad("搜索词无效或过长"));
    }
    let requested = match query.mode.as_deref() {
        None | Some("hybrid") => "hybrid",
        Some("semantic") => "semantic",
        Some("keyword") => "keyword",
        _ => return Err(bad("未知搜索模式")),
    };
    let pending = match query.state.as_deref() {
        None => false,
        Some("pending") => true,
        _ => return Err(bad("无效的筛选条件")),
    };
    let literal = query
        .q
        .replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_");
    let pattern = format!("%{literal}%");
    let offset = i64::from(query.offset);
    let mut s = scope(pool, h, pid).await?;
    let mut status = "disabled";
    let mut mode = "keyword";
    let mut vector_page = None;
    if let Some(model) = provider.filter(|m| m.enabled(pid)) {
        let (missing,failed,available):(bool,bool,bool)=sqlx::query_as(
            "SELECT EXISTS(SELECT FROM search_items WHERE project_id=$1 AND model<>$2),
            EXISTS(SELECT FROM search_items WHERE project_id=$1 AND model<>$2 AND lease IS NULL AND retry_at>now()),
            EXISTS(SELECT FROM search_items WHERE project_id=$1 AND model=$2)"
        ).bind(pid).bind(&model.fingerprint).fetch_one(&mut *s.tx).await?;
        status = if failed {
            "unavailable"
        } else if missing {
            "indexing"
        } else {
            "ready"
        };
        if requested != "keyword" && !query.q.trim().is_empty() && available {
            // Never send a query before authorization. Recheck after inference in
            // case someone revoked access while the model was running.
            s.tx.rollback().await?;
            let embedding = model.query(&query.q).await;
            s = scope(pool, h, pid).await?;
            if let Some(query_vector) = embedding {
                let valid:bool=sqlx::query_scalar("SELECT COALESCE((SELECT vector_dims(chunks[1])=vector_dims($3::text::vector) FROM search_items WHERE project_id=$1 AND model=$2 LIMIT 1),false)")
                    .bind(pid).bind(&model.fingerprint).bind(&query_vector).fetch_one(&mut *s.tx).await?;
                if valid {
                    let ids: Vec<(String, Uuid)> = sqlx::query_as(include_str!("rank.sql"))
                        .bind(pid)
                        .bind(&model.fingerprint)
                        .bind(query_vector)
                        .bind(model.min_score)
                        .bind(pending)
                        .bind(requested == "hybrid")
                        .bind(&pattern)
                        .bind(offset)
                        .fetch_all(&mut *s.tx)
                        .await?;
                    vector_page = Some(hydrate(&mut s, ids).await?);
                    mode = requested;
                } else {
                    status = "unavailable"
                }
            } else {
                status = "unavailable"
            }
        }
    }
    let (mut records, mut versions) = match vector_page {
        Some(page) => page,
        None => keyword(&mut s, &pattern, pending, offset).await?,
    };
    let more = records.len() > 50 || versions.len() > 50;
    records.truncate(50);
    versions.truncate(50);
    Ok(Matches {
        records,
        versions,
        more,
        search_mode: mode,
        semantic_status: status,
        chat_enabled: false,
    })
}

async fn hydrate(s: &mut projects::Scope, ids: Vec<(String, Uuid)>) -> Result<Page, Error> {
    let (mut records, mut versions) = (vec![], vec![]);
    for (kind, id) in ids {
        if kind == "record" {
            records.push(id)
        } else {
            versions.push(id)
        }
    }
    let rows:Vec<Value>=sqlx::query_scalar("SELECT to_jsonb(r)-'project_id' FROM records r WHERE project_id=$1 AND id=ANY($2) ORDER BY array_position($2,id)")
        .bind(s.pid).bind(records).fetch_all(&mut *s.tx).await?;
    let sql = format!(
        "{VERSION} AND v.id=ANY($2) AND v.state IN ('active','pending') ORDER BY array_position($2,v.id)"
    );
    let rules: Vec<Value> = sqlx::query_scalar(&sql)
        .bind(s.pid)
        .bind(versions)
        .fetch_all(&mut *s.tx)
        .await?;
    Ok((rows, rules))
}

async fn keyword(
    s: &mut projects::Scope,
    pattern: &str,
    pending: bool,
    offset: i64,
) -> Result<Page, Error> {
    let pid = s.pid;
    let records: Vec<Value> = if pending {
        vec![]
    } else {
        sqlx::query_scalar("SELECT to_jsonb(r)-'project_id' FROM records r
        WHERE project_id=$1 AND lower(text) LIKE lower($2) ESCAPE '!' ORDER BY created_at DESC,id LIMIT 51 OFFSET $3")
        .bind(pid).bind(pattern).bind(offset).fetch_all(&mut *s.tx).await?
    };
    let sql=format!("{VERSION} AND v.state IN ('active','pending') AND (NOT $3 OR v.state='pending') AND
        (lower(v.title) LIKE lower($2) ESCAPE '!' OR lower(v.body) LIKE lower($2) ESCAPE '!' OR EXISTS(
        SELECT FROM evidence e JOIN records r ON (r.project_id,r.id)=(e.project_id,e.record_id)
        WHERE (e.project_id,e.version_id)=(v.project_id,v.id) AND lower(r.text) LIKE lower($2) ESCAPE '!'))
        ORDER BY v.created_at DESC,v.id LIMIT 51 OFFSET $4");
    let versions: Vec<Value> = sqlx::query_scalar(&sql)
        .bind(pid)
        .bind(pattern)
        .bind(pending)
        .bind(offset)
        .fetch_all(&mut *s.tx)
        .await?;
    Ok((records, versions))
}
