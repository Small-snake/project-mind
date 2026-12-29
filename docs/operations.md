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

运行中的应用与显式配置的 `PMIND_DB` 不一致时，备份和升级都会停止。未配置库名时，备份跟随运行库，升级还会核对重建时使用的默认库 `pmind`。如果曾临时指定恢复库，请先用 `docker compose exec app printenv PMIND_DB` 核对当前库，写入 `.env` 并清除终端中临时的同名变量，再执行升级。应用未运行时请明确设置 `PMIND_DB`。

## 公司私有 CA / Private CA

如果公司模型的 HTTPS 证书由内部 CA 签发，请向运维获取 PEM 格式的 CA 公共证书。只挂载根证书或 CA 证书包，勿挂载私钥。证书文件须可由容器用户 65532 读取。修改部署目录的 `.env`，已有 `COMPOSE_FILE` 时在原列表末尾追加 `:compose.ca.yaml`，保留本地检索等已有配置。以下示例适用于 Linux 和 macOS。

```dotenv
PMIND_CA_HOST_FILE=/etc/company/root-ca.pem
COMPOSE_FILE=compose.yaml:compose.ca.yaml
```

使用新版本镜像运行 `docker compose up -d --force-recreate app`，然后在模型设置中获取模型并测试连接。此配置覆盖模型发现、聊天及向量请求。轮换证书后重新创建应用。若需要同时启用内置 Ollama，请先运行 `sh scripts/local-search.sh`，再将文件列表设为 `compose.yaml:compose.local.yaml:compose.ca.yaml` 并重建应用。

若知识库网站也使用内部 CA，请在运行 CLI 或 MCP 的电脑上设置 `export PMIND_CA_FILE=/etc/company/root-ca.pem`。使用管理员提供的绝对路径，把证书放在业务仓库以外。命令行和服务端都保留公共根证书和主机名校验。浏览器的信任设置由公司单独管理。

For private HTTPS model endpoints, append `compose.ca.yaml` to your Compose files and set `PMIND_CA_HOST_FILE` to the host path of the public CA bundle. Recreate the app. For a private HTTPS ProjectMind site, set `PMIND_CA_FILE` to a trusted absolute PEM path on each CLI or MCP host. Public roots and hostname checks remain enabled.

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
