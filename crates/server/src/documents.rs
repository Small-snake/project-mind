//! Import extracted text as immutable, individually citable records.
use super::*;
use projects::{Scope, scope};

#[derive(Deserialize)]
pub struct Batch {
    documents: Vec<knowledge::Capture>,
}
#[derive(Deserialize)]
pub struct Category {
    category: Option<String>,
}

fn category(value: Option<&str>) -> Result<Option<&str>, Error> {
    let Some(name) = value.filter(|s| !s.trim().is_empty()) else {
        return Ok(None);
    };
    let name = label(name)?;
    if name.chars().count() > 40 {
        return Err(bad("分类最多 40 个字符"));
    }
    Ok(Some(name))
}

pub async fn insert(
    s: &mut Scope,
    text: &str,
    source: &str,
    group: Option<&str>,
) -> Result<Value, Error> {
    Ok(sqlx::query_scalar("INSERT INTO records(project_id,text,source,author,category) VALUES($1,$2,$3,$4,$5) RETURNING to_jsonb(records)-'project_id'")
        .bind(s.pid).bind(text).bind(label(source)?).bind(&s.user.name).bind(category(group)?)
        .fetch_one(&mut *s.tx).await?)
}

pub async fn import(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path(pid): Path<Uuid>,
    Json(batch): Json<Batch>,
) -> Api {
    let mut s = projects::exclusive(&pool, &h, pid).await?;
    s.contribute()?;
    let count = batch.documents.len();
    if !(1..=20).contains(&count)
        || batch.documents.iter().map(|d| d.text.len()).sum::<usize>() > 1024 * 1024
    {
        return Err(bad("每次最多导入 20 份文档，提取的文字合计不超过 1 MiB"));
    }
    let mut records = Vec::new();
    for doc in batch.documents {
        let name = label(doc.source.as_deref().unwrap_or(""))?;
        if name.chars().count() > 140 || doc.text.trim().is_empty() || doc.text.contains('\0') {
            return Err(bad("请检查文件名长度（最多 140 个字符）和文档内容"));
        }
        let mut text = doc.text.as_str();
        let mut part = 0;
        while !text.is_empty() {
            part += 1;
            let mut end = text.len().min(65536);
            while !text.is_char_boundary(end) {
                end -= 1
            }
            if end < text.len() {
                // Keep paragraph boundaries when practical, without dropping whitespace.
                if let Some(i) = text[..end].rfind('\n').filter(|i| *i >= 32768)
                    && !text[..i].trim().is_empty()
                {
                    end = i + 1
                }
                // A trailing newline can spill into a record of its own. Move
                // the last non-whitespace character with it, preserving bytes.
                if text[end..].trim().is_empty()
                    && let Some((i, _)) = text[..end].trim_end().char_indices().next_back()
                {
                    end = i;
                }
            }
            if text[..end].trim().is_empty() {
                return Err(bad("文档连续空白过长，无法保留原文并分段，请检查后重试"));
            }
            let (chunk, rest) = text.split_at(end);
            let source = if doc.text.len() > 65536 {
                format!("{name} · 第 {part} 段")
            } else {
                name.to_owned()
            };
            let row = insert(&mut s, chunk, &source, doc.category.as_deref()).await?;
            records.push(row["id"].clone());
            text = rest;
        }
    }
    s.audit(json!({"action":"import","documents":count,"records":records}))
        .await?;
    s.tx.commit().await?;
    Ok(Json(json!({"documents":count,"records":records})))
}

pub async fn categories(State(pool): State<PgPool>, h: HeaderMap, Path(pid): Path<Uuid>) -> Api {
    let mut s = scope(&pool, &h, pid).await?;
    let rows:Vec<String>=sqlx::query_scalar("SELECT DISTINCT category FROM records WHERE project_id=$1 AND category IS NOT NULL ORDER BY category")
        .bind(pid).fetch_all(&mut *s.tx).await?;
    Ok(Json(json!(rows)))
}

pub async fn classify(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path((pid, id)): Path<(Uuid, Uuid)>,
    Json(input): Json<Category>,
) -> Api {
    let mut s = projects::exclusive(&pool, &h, pid).await?;
    s.manage()?;
    let group = category(input.category.as_deref())?;
    sqlx::query("UPDATE records SET category=$3 WHERE project_id=$1 AND id=$2 RETURNING id")
        .bind(pid)
        .bind(id)
        .bind(group)
        .fetch_one(&mut *s.tx)
        .await?;
    s.audit(json!({"action":"classify","record":id,"category":group}))
        .await?;
    s.tx.commit().await?;
    Ok(Json(json!({})))
}

pub async fn conflicts(
    State(pool): State<PgPool>,
    h: HeaderMap,
    Path(pid): Path<Uuid>,
    Query(query): Query<knowledge::History>,
) -> Api {
    let mut s = scope(&pool, &h, pid).await?;
    let rows: Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('state',state,'body',body,'title',title) FROM versions
         WHERE project_id=$1 AND title=$2 AND state IN ('active','pending')
         ORDER BY state,created_at DESC LIMIT 10",
    )
    .bind(pid)
    .bind(label(&query.title)?)
    .fetch_all(&mut *s.tx)
    .await?;
    Ok(Json(Value::Array(rows)))
}
