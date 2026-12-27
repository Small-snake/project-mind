BEGIN;
CREATE EXTENSION IF NOT EXISTS pg_trgm;
CREATE EXTENSION IF NOT EXISTS vector;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
CREATE ROLE pmind_app LOGIN NOSUPERUSER NOBYPASSRLS;
CREATE TABLE users (
 id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
 username text UNIQUE NOT NULL, password text NOT NULL, admin bool NOT NULL DEFAULT false
);
CREATE TABLE projects (
 id uuid PRIMARY KEY DEFAULT gen_random_uuid(), name text NOT NULL UNIQUE
);
CREATE TABLE members (
 project_id uuid NOT NULL REFERENCES projects, user_id uuid NOT NULL REFERENCES users,
 role text NOT NULL CHECK(role IN ('reader','contributor','maintainer')),
 PRIMARY KEY(project_id,user_id)
);
CREATE INDEX ON members(user_id);
-- Identity index is read before entering a project. Store digests, never bearer values.
CREATE TABLE credentials (
 id uuid PRIMARY KEY DEFAULT gen_random_uuid(), digest bytea NOT NULL UNIQUE,
 user_id uuid NOT NULL REFERENCES users, project_id uuid REFERENCES projects,
 name text NOT NULL, can_write bool NOT NULL DEFAULT false,
 expires_at timestamptz NOT NULL,
 FOREIGN KEY(project_id,user_id) REFERENCES members ON DELETE CASCADE
);
CREATE TABLE records (
 project_id uuid NOT NULL REFERENCES projects, id uuid NOT NULL DEFAULT gen_random_uuid(),
 text text NOT NULL, source text NOT NULL, author text NOT NULL REFERENCES users(username),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(), PRIMARY KEY(project_id,id)
);
CREATE INDEX ON records(project_id,created_at DESC);
CREATE INDEX ON records USING gin(lower(text) gin_trgm_ops);
CREATE TABLE versions (
 project_id uuid NOT NULL REFERENCES projects, id uuid NOT NULL DEFAULT gen_random_uuid(),
 title text NOT NULL, body text NOT NULL,
 state text NOT NULL CHECK(state IN ('active','pending','superseded','rejected')),
 author text NOT NULL REFERENCES users(username), created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(project_id,id)
);
CREATE UNIQUE INDEX active_per_title ON versions(project_id,title) WHERE state='active';
CREATE INDEX ON versions(project_id,title,created_at DESC);
CREATE TABLE evidence (
 project_id uuid NOT NULL, version_id uuid NOT NULL, record_id uuid NOT NULL,
 position int NOT NULL, PRIMARY KEY(project_id,version_id,record_id),
 FOREIGN KEY(project_id,version_id) REFERENCES versions,
 FOREIGN KEY(project_id,record_id) REFERENCES records
);
CREATE INDEX ON evidence(project_id,record_id);
CREATE TABLE audit (
 project_id uuid NOT NULL REFERENCES projects, actor text NOT NULL,
 event jsonb NOT NULL, created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
DO $$
DECLARE t text;
BEGIN
 FOREACH t IN ARRAY ARRAY['records','versions','evidence','audit'] LOOP
  EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
  EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
  EXECUTE format('CREATE POLICY scope ON %I USING (project_id = nullif(current_setting(''pmind.project'',true),'''')::uuid)', t);
 END LOOP;
END $$;
GRANT SELECT,INSERT ON users,projects,records,versions,evidence,audit,members,credentials TO pmind_app;
GRANT UPDATE(role),DELETE ON members TO pmind_app;
GRANT UPDATE(title,state) ON versions TO pmind_app;
GRANT DELETE ON credentials TO pmind_app;
COMMIT;
