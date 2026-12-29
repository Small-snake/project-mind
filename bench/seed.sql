-- Only run inside the disposable benchmark database. Install the prepared
-- embeddings in the same transaction so the worker never sees a partial seed.
BEGIN;
ALTER TABLE records DISABLE TRIGGER index_record;
ALTER TABLE versions DISABLE TRIGGER index_version;
DO $$
DECLARE p record;
BEGIN
 FOR p IN SELECT id, name FROM projects ORDER BY name LOOP
  INSERT INTO records(project_id,id,text,source,author,created_at)
  SELECT p.id, lpad(n::text,32,'0')::uuid,
         p.name||'|'||n||' '||b.topic||'，本次调整自下月起执行。适用范围以签收日期为准。',
         '项目评审', 'owner', '2025-01-01'::timestamptz+n*interval '1 second'
  FROM generate_series(:start_n,:end_n) n JOIN buckets b ON b.i=n%40 ORDER BY n;
  INSERT INTO versions(project_id,id,title,body,author,state)
  SELECT p.id,lpad(n::text,32,'0')::uuid,'政策 '||n,'参见相关项目原文','owner','active'
  FROM generate_series(:start_n,:end_n) n WHERE n%400<4;
  INSERT INTO evidence
  SELECT p.id,id,id,0 FROM versions
  WHERE project_id=p.id AND id>lpad((:start_n-1)::text,32,'0')::uuid;
  INSERT INTO search_items(project_id,kind,item_id,model,chunks)
  SELECT p.id,'record',lpad(n::text,32,'0')::uuid, b.model, ARRAY[b.embedding]
  FROM generate_series(:start_n,:end_n) n JOIN buckets b ON b.i=n%40 ORDER BY n;
  INSERT INTO search_items(project_id,kind,item_id,model,chunks)
  SELECT p.id,'version',id,b.model,ARRAY[b.embedding]
  FROM versions CROSS JOIN buckets b WHERE b.i=4 AND project_id=p.id AND id>lpad((:start_n-1)::text,32,'0')::uuid;
 END LOOP;
END $$;
ALTER TABLE records ENABLE TRIGGER index_record;
ALTER TABLE versions ENABLE TRIGGER index_version;
COMMIT;
VACUUM ANALYZE records;
VACUUM ANALYZE versions;
VACUUM ANALYZE evidence;
VACUUM ANALYZE search_items;
