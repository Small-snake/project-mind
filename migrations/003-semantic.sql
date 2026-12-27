-- Safe to apply again on an existing installation. No model calls in write transactions.
BEGIN;
CREATE TABLE IF NOT EXISTS search_items (
    project_id uuid NOT NULL,
    item_id uuid NOT NULL,
    kind text NOT NULL CHECK(kind IN ('record','version')),
    record_id uuid GENERATED ALWAYS AS (CASE WHEN kind='record' THEN item_id END) STORED,
    version_id uuid GENERATED ALWAYS AS (CASE WHEN kind='version' THEN item_id END) STORED,
    model text NOT NULL DEFAULT '',
    chunks vector[] NOT NULL DEFAULT '{}',
    lease uuid,
    retry_at timestamptz NOT NULL DEFAULT '-infinity',
    PRIMARY KEY(project_id,kind,item_id),
    FOREIGN KEY(project_id,record_id) REFERENCES records ON DELETE CASCADE,
    FOREIGN KEY(project_id,version_id) REFERENCES versions ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS search_backlog ON search_items(project_id, retry_at);
ALTER TABLE search_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE search_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS scope ON search_items;
CREATE POLICY scope ON search_items USING (
    project_id = nullif(current_setting('pmind.project',true),'')::uuid
);
GRANT SELECT,INSERT,UPDATE(model,chunks,lease,retry_at) ON search_items TO pmind_app;

CREATE OR REPLACE FUNCTION enqueue_embedding() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO search_items(project_id,item_id,kind) VALUES(NEW.project_id,NEW.id,TG_ARGV[0])
    ON CONFLICT (project_id,kind,item_id) DO UPDATE
    SET model='', chunks='{}', lease=NULL, retry_at='-infinity';
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS index_record ON records;
CREATE TRIGGER index_record AFTER INSERT ON records
FOR EACH ROW EXECUTE FUNCTION enqueue_embedding('record');
DROP TRIGGER IF EXISTS index_version ON versions;
CREATE TRIGGER index_version AFTER INSERT OR UPDATE OF title,body ON versions
FOR EACH ROW EXECUTE FUNCTION enqueue_embedding('version');

INSERT INTO search_items(project_id,item_id,kind)
SELECT project_id,id,'record' FROM records UNION ALL
SELECT project_id,id,'version' FROM versions
ON CONFLICT DO NOTHING;
COMMIT;
