//! The durable queue is search_items itself. Leases survive restarts and
//! prevent a stale worker from publishing vectors after a rule title changes.
use super::*;
use embedding::Embedder;
use std::{sync::Arc, time::Duration};
use tokio::time::{Instant, sleep_until, timeout};

pub async fn run(pool: PgPool, model: Arc<Embedder>) {
    // Refresh idle projects on the same two-second cadence even when a
    // different project has a large import. Give each busy project one turn.
    let mut active = Vec::new();
    let mut refresh = Instant::now();
    loop {
        if Instant::now() >= refresh {
            refresh = Instant::now() + Duration::from_secs(2);
            match sqlx::query_scalar::<_, Uuid>("SELECT id FROM projects ORDER BY id")
                .fetch_all(&pool)
                .await
            {
                Ok(ids) => active = ids.into_iter().filter(|id| model.enabled(*id)).collect(),
                Err(_) => eprintln!("Cannot enumerate search projects"),
            }
        }
        let mut next = Vec::new();
        for pid in active {
            match index_batch(&pool, pid, &model).await {
                Ok(true) => next.push(pid),
                Ok(false) => (),
                Err(_) => eprintln!(
                    "Search indexing failed for project {pid}. Check migrations 003 and 005."
                ),
            }
        }
        active = next;
        if active.is_empty() {
            sleep_until(refresh).await;
        }
    }
}

async fn index_batch(pool: &PgPool, pid: Uuid, model: &Embedder) -> Result<bool, Error> {
    let mut tx = pool.begin().await?;
    projects::set_scope(&mut tx, pid).await?;
    let lease = Uuid::new_v4();

    // Use two bounded ranges of search_model_queue rather than scanning
    // model <> current on every idle project. Deferred retries stay deferred.
    let mut items: Vec<(String, Uuid, String)> = sqlx::query_as(
        r#"
        WITH pending AS MATERIALIZED (
          SELECT coalesce(
            (SELECT model FROM search_items WHERE project_id=$1 AND model<$2 AND retry_at<=now()
             ORDER BY model,retry_at LIMIT 1),
            (SELECT model FROM search_items WHERE project_id=$1 AND model>$2 AND retry_at<=now()
             ORDER BY model,retry_at LIMIT 1)) AS previous
        ), candidate AS MATERIALIZED (
          SELECT kind,item_id FROM search_items
          WHERE (SELECT previous FROM pending) IS NOT NULL
            AND project_id=$1 AND model=(SELECT previous FROM pending) AND retry_at<=now()
          ORDER BY retry_at LIMIT 8 FOR UPDATE SKIP LOCKED
        )
        SELECT kind,item_id,CASE kind
          WHEN 'record' THEN (SELECT text FROM records WHERE project_id=$1 AND id=c.item_id)
          ELSE (SELECT title||chr(10)||body FROM versions WHERE project_id=$1 AND id=c.item_id)
        END FROM candidate c
        "#,
    )
    .bind(pid)
    .bind(&model.fingerprint)
    .fetch_all(&mut *tx)
    .await?;
    if items.is_empty() {
        tx.commit().await?;
        return Ok(false);
    }
    // Give multi-chunk documents the full lease and timeout. Never put two
    // projects in the same provider request.
    if let Some(i) = items
        .iter()
        .position(|(_, _, t)| !embedding::single_chunk(t))
    {
        items.truncate(i.max(1));
    }
    let kinds: Vec<_> = items.iter().map(|(k, _, _)| k.as_str()).collect();
    let ids: Vec<_> = items.iter().map(|(_, id, _)| *id).collect();
    sqlx::query(
        "UPDATE search_items s SET lease=$4,retry_at=now()+interval '3 minutes'
      FROM unnest($2::text[],$3::uuid[]) c(kind,id)
      WHERE s.project_id=$1 AND (s.kind,s.item_id)=(c.kind,c.id)",
    )
    .bind(pid)
    .bind(kinds)
    .bind(ids)
    .bind(lease)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let texts: Vec<_> = items
        .iter_mut()
        .map(|(_, _, t)| std::mem::take(t))
        .collect();
    let results = timeout(Duration::from_secs(150), model.documents(&texts))
        .await
        .unwrap_or_else(|_| vec![None; items.len()]);
    let mut tx = pool.begin().await?;
    projects::set_scope(&mut tx, pid).await?;
    let mut progress = false;
    for ((kind, id, _), chunks) in items.into_iter().zip(results) {
        if let Some(vectors) = chunks {
            sqlx::query("UPDATE search_items SET model=$5,chunks=ARRAY(SELECT x::vector FROM unnest($6::text[]) x),lease=NULL,retry_at='-infinity' WHERE project_id=$1 AND kind=$2 AND item_id=$3 AND lease=$4")
              .bind(pid).bind(kind).bind(id).bind(lease).bind(&model.fingerprint).bind(vectors).execute(&mut *tx).await?;
            progress = true;
        } else {
            sqlx::query("UPDATE search_items SET lease=NULL,retry_at=now()+interval '30 seconds' WHERE project_id=$1 AND kind=$2 AND item_id=$3 AND lease=$4")
              .bind(pid).bind(kind).bind(id).bind(lease).execute(&mut *tx).await?;
            eprintln!("Embedding unavailable for project {pid}. Will retry.");
        }
    }
    tx.commit().await?;
    Ok(progress)
}
