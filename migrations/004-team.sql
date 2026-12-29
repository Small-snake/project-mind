-- Additive upgrade. Project data stays under the existing RLS policies.
BEGIN;
ALTER TABLE users ADD COLUMN IF NOT EXISTS disabled boolean NOT NULL DEFAULT false;
ALTER TABLE records ADD COLUMN IF NOT EXISTS category text;
CREATE INDEX IF NOT EXISTS project_categories ON records(project_id, category);
CREATE INDEX IF NOT EXISTS recent_audit ON audit(project_id, created_at DESC);
CREATE TABLE IF NOT EXISTS account_audit (
 actor text NOT NULL, event jsonb NOT NULL, created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
GRANT SELECT,INSERT ON account_audit TO pmind_app;
GRANT UPDATE(password,disabled) ON users TO pmind_app;
GRANT UPDATE(category) ON records TO pmind_app;
COMMIT;
