# Operations / 运维

## Backup and restore / 备份与恢复

Run from the deployment directory. Use a private path outside the repository. Dumps include all projects and password hashes but exclude session and token data. Restore only trusted dumps. A new database name is required. Existing databases are never overwritten.

在部署目录执行，备份文件放在仓库外。备份包含所有项目和账号密码哈希，不含会话和访问令牌。只恢复可信备份。目标必须是同一套数据库服务中尚不存在的新库。

```sh
sh scripts/backup.sh "$HOME/pmind.dump"
sh scripts/restore.sh "$HOME/pmind.dump" restored_pmind
docker compose exec db psql -U postgres -d restored_pmind -c 'SELECT count(*) FROM records'
```

Stop writes before cutover. Set `PMIND_DB=restored_pmind` in the local .env file and run `docker compose up -d --force-recreate app`. Verify sign-in, history and evidence, then issue fresh tokens. To roll back before accepting new writes, reset PMIND_DB to pmind and recreate the app. The original volume remains intact.

切换前暂停写入。在 .env 增加 `PMIND_DB=restored_pmind` 后执行上述重建应用命令，验证登录、历史和证据并重新签发令牌。恢复写入前可改回原库 pmind 并重建应用。初始化 SQL 仅在空卷上运行。

## Verification / 验证

```sh
cargo test --workspace --locked
(cd web && npm ci && npm test && npm run build)
sh scripts/configure.sh
docker compose build app
sh tests/check.sh
sh tests/check-search.sh
```

The two integration scripts require Python 3, Docker Compose, curl and OpenSSL. Each creates separate Compose projects with generated credentials and deletes only its own test volumes on exit. Never run tests/smoke.py directly against a populated database.

最后两条命令在独立的临时 Compose 项目中测试数据库隔离、角色、规则历史、CLI、MCP、备份恢复和两种向量接口。仅清理临时实例。
