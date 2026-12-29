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

备份和检索升级脚本通过 `docker compose config --environment` 解析配置，并核对正在运行的应用所用数据库。如果显式设置的 `PMIND_DB` 与应用不一致，脚本会停止。请检查当前终端和 `.env` 的配置，确认切换完成后再重试。应用未运行时请明确设置 `PMIND_DB`。只有检索升级脚本在仅存在默认业务库 `pmind` 时能自动选择该库。

## 持久化配置

数据库备份不包含模型配置、初始化密钥或数据库角色密码。保留已有的 `.env`、`pgdata`、`bootstrap`、`settings` 卷。自动部署的应用密码保存在 `bootstrap` 卷，已初始化实例请勿重新生成数据库密码。数据库管理员可在部署机通过 `docker compose exec db psql -U postgres -d pmind` 进入本地管理会话。

网页保存的模型密钥在 `settings` 卷的 `chat.json` 内以明文存储。限制 Docker 和卷备份的访问权限。迁移到全新环境可以只恢复数据库备份，然后重新配置模型并核对允许提问的项目。

## Verification / 验证

```sh
cargo test --workspace --locked
(cd web && npm ci && npm test && npm run build)
docker compose build app
sh tests/check.sh
sh tests/check-search.sh
```

The two integration scripts require Python 3, Docker Compose, curl and OpenSSL. Each creates separate Compose projects with generated credentials and deletes only its own test volumes on exit. Never run tests/smoke.py directly against a populated database.

最后两条命令在独立的临时 Compose 项目中测试数据库隔离、角色、规则历史、CLI、MCP、备份恢复和两种向量接口。仅清理临时实例。
