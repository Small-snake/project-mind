-- Standalone statement: allow writes during an upgrade on a large instance.
-- Duplicate keys share btree posting lists for already indexed documents.
CREATE INDEX CONCURRENTLY IF NOT EXISTS search_model_queue
    ON search_items(project_id,model,retry_at);
