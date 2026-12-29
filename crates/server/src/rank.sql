-- Exact cosine within the authorized project and model. Take the best chunk
-- per document, then let evidence retrieve its active / proposed rules.
-- $9 is internal Q&A mode. Filter before either row_number() so proposals
-- cannot push current rules off the page. Keep linked records as rule hits.
WITH eligible AS MATERIALIZED (
  SELECT 'record' AS kind,id FROM records WHERE $10::text IS NOT NULL AND project_id=$1 AND category=$10
  UNION ALL
  SELECT 'version',e.version_id FROM evidence e JOIN records r ON (r.project_id,r.id)=(e.project_id,e.record_id)
  WHERE $10::text IS NOT NULL AND e.project_id=$1 AND r.category=$10
), similarities AS MATERIALIZED (
  SELECT s.kind,s.item_id AS id,
         max(CASE WHEN vector_dims(chunk)=vector_dims($3::text::vector)
             THEN 1 - (chunk <=> $3::text::vector) END) AS score
  FROM search_items s CROSS JOIN LATERAL unnest(s.chunks) AS chunk
  WHERE s.project_id=$1 AND s.model=$2
  GROUP BY s.kind,s.item_id
), candidates AS (
  SELECT kind,id,score FROM similarities
  UNION ALL
  SELECT 'version',e.version_id,s.score
  FROM similarities s JOIN evidence e ON e.project_id=$1 AND e.record_id=s.id
  WHERE s.kind='record'
), semantic AS (
  SELECT c.kind,c.id,row_number() OVER (PARTITION BY c.kind ORDER BY max(c.score) DESC,c.id) AS pos
  FROM candidates c
  WHERE c.score >= $4 AND ($10::text IS NULL OR (c.kind,c.id) IN (SELECT * FROM eligible)) AND (
      (c.kind='record' AND NOT $5 AND (NOT $9 OR NOT EXISTS (
          SELECT FROM evidence e WHERE e.project_id=$1 AND e.record_id=c.id)))
      OR (c.kind='version' AND EXISTS (
        SELECT FROM versions v WHERE v.project_id=$1 AND v.id=c.id
        AND v.state IN ('active','pending') AND (NOT $5 OR v.state='pending') AND (NOT $9 OR v.state='active')
      )))
  GROUP BY c.kind,c.id
), literal_records AS MATERIALIZED (
  SELECT id,created_at FROM records
  WHERE $6 AND project_id=$1 AND lower(text) LIKE lower($7) ESCAPE '!'
), literal AS (
  SELECT 'record' AS kind,id,row_number() OVER (ORDER BY created_at DESC,id) AS pos
  FROM literal_records r WHERE NOT $5 AND ($10::text IS NULL OR ('record',r.id) IN (SELECT * FROM eligible)) AND (NOT $9 OR NOT EXISTS (
      SELECT FROM evidence e WHERE e.project_id=$1 AND e.record_id=r.id))
  UNION ALL
  SELECT 'version',v.id,row_number() OVER (ORDER BY v.created_at DESC,v.id)
  FROM versions v WHERE $6 AND v.project_id=$1 AND ($10::text IS NULL OR ('version',v.id) IN (SELECT * FROM eligible))
    AND v.state IN ('active','pending') AND (NOT $5 OR v.state='pending') AND (NOT $9 OR v.state='active')
    AND (lower(v.title) LIKE lower($7) ESCAPE '!' OR lower(v.body) LIKE lower($7) ESCAPE '!'
      OR EXISTS(SELECT FROM evidence e JOIN literal_records r ON r.id=e.record_id
                WHERE e.project_id=$1 AND e.version_id=v.id))
), fused AS (
  SELECT kind,id,
    coalesce(1.0/(60+l.pos),0)+coalesce(1.0/(60+s.pos),0) AS score,
    l.pos AS literal_position
  FROM literal l FULL JOIN semantic s USING(kind,id)
), ranked AS (
  SELECT kind,id,row_number() OVER (PARTITION BY kind ORDER BY score DESC,literal_position,id) AS pos
  FROM fused
)
SELECT kind,id FROM ranked WHERE pos>$8::bigint AND pos<=($8::bigint+51)
ORDER BY kind,pos
