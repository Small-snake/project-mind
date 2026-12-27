//! The durable queue is search_items itself. Leases survive restarts and
//! prevent a stale worker from publishing vectors after a rule title changes.
use super::*;
use embedding::Embedder;
use std::{sync::Arc, time::Duration};
use tokio::time::{sleep, timeout};

pub async fn run(pool: PgPool, model: Arc<Embedder>) {
    loop {
        let mut busy = false;
        match sqlx::query_scalar::<_, Uuid>("SELECT id FROM projects ORDER BY id")
            .fetch_all(&pool)
            .await
        {
            Ok(ids) => {
                for pid in ids.into_iter().filter(|id| model.enabled(*id)) {
                    match index_one(&pool, pid, &model).await {
                        Ok(progress) => busy |= progress,
                        Err(_) => eprintln!(
                            "Search indexing failed for project {pid}. Check migration 003."
                        ),
                    }
                }
            }
            Err(_) => eprintln!("Cannot enumerate search projects"),
        }
        if !busy {
            sleep(Duration::from_secs(2)).await;
        }
    }
}

async fn index_one(pool: &PgPool, pid: Uuid, model: &Embedder) -> Result<bool, Error> {
    let mut tx = pool.begin().await?;
    projects::set_scope(&mut tx, pid).await?;
    let lease = Uuid::new_v4();
    let item: Option<(String, Uuid, String)> = sqlx::query_as(
        r#"
        WITH candidate AS (
          SELECT kind,item_id FROM search_items
          WHERE project_id=$1 AND model<>$2 AND retry_at<=now()
          ORDER BY retry_at,item_id LIMIT 1 FOR UPDATE SKIP LOCKED
        )
        UPDATE search_items s SET lease=$3,retry_at=now()+interval '3 minutes'
        FROM candidate c WHERE s.project_id=$1 AND (s.kind,s.item_id)=(c.kind,c.item_id)
        RETURNING s.kind,s.item_id,CASE s.kind
            WHEN 'record' THEN (SELECT text FROM records WHERE project_id=$1 AND id=s.item_id)
            ELSE (SELECT title||chr(10)||body FROM versions WHERE project_id=$1 AND id=s.item_id)
        END
    "#,
    )
    .bind(pid)
    .bind(&model.fingerprint)
    .bind(lease)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    let Some((kind, id, text)) = item else {
        return Ok(false);
    };
    // Don't hold a pool connection while the model runs.
    let chunks = timeout(Duration::from_secs(150), model.document(&text))
        .await
        .ok()
        .flatten();
    let mut tx = pool.begin().await?;
    projects::set_scope(&mut tx, pid).await?;
    let success = chunks.is_some();
    if let Some(vectors) = chunks {
        sqlx::query("UPDATE search_items SET model=$5,chunks=ARRAY(SELECT x::vector FROM unnest($6::text[]) x),lease=NULL,retry_at='-infinity' WHERE project_id=$1 AND kind=$2 AND item_id=$3 AND lease=$4")
          .bind(pid).bind(kind).bind(id).bind(lease).bind(&model.fingerprint).bind(vectors).execute(&mut *tx).await?;
    } else {
        sqlx::query("UPDATE search_items SET lease=NULL,retry_at=now()+interval '30 seconds' WHERE project_id=$1 AND kind=$2 AND item_id=$3 AND lease=$4")
          .bind(pid).bind(kind).bind(id).bind(lease).execute(&mut *tx).await?;
        eprintln!("Embedding unavailable for project {pid}. Will retry.");
    }
    tx.commit().await?;
    Ok(success)
}
