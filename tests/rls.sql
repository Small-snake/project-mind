\set ON_ERROR_STOP on
BEGIN;
SET LOCAL ROLE pmind_app;
DO $$
DECLARE
 a uuid;
 b uuid;
 u uuid;
 r uuid;
BEGIN
 INSERT INTO users(username,password) VALUES ('rls_test','unusable') RETURNING id INTO u;
 INSERT INTO projects(name) VALUES ('A') RETURNING id INTO a;
 INSERT INTO projects(name) VALUES ('B') RETURNING id INTO b;
 PERFORM set_config('pmind.project',a::text,true);
 INSERT INTO records(project_id,text,author,source) VALUES(a,'A','rls_test','test') RETURNING id INTO r;
 PERFORM set_config('pmind.project',b::text,true);
 ASSERT NOT EXISTS (SELECT FROM records WHERE id=r);
 BEGIN
  INSERT INTO records(project_id,text,author,source) VALUES(a,'B','rls_test','test');
  RAISE EXCEPTION 'foreign write allowed';
 EXCEPTION WHEN insufficient_privilege THEN NULL;
 END;
 PERFORM set_config('pmind.project','',true);
 ASSERT NOT EXISTS (SELECT FROM records);
END $$;
ROLLBACK;
