# Search modes / 检索配置

## Local setup / 本机模型

From the repository root run `sh scripts/local-search.sh`. This opts all projects into local indexing, starts PostgreSQL and Ollama, applies migrations 003, 004 and 005, downloads [Qwen3 Embedding 0.6B](https://ollama.com/library/qwen3-embedding:0.6b) if absent and starts the app. In this configuration the app does not send project text to a cloud model. After a successful start the script saves `COMPOSE_FILE=compose.yaml:compose.local.yaml` in `.env` unless a custom value is present. Use the export below only to override a custom value in the current shell.

在仓库根目录运行 `sh scripts/local-search.sh`。首次使用需要联网下载镜像和约 639 MB 模型。向量计算在本地 Ollama 容器执行，所有项目分别索引。启动成功后，脚本在 `.env` 中保存本地模式，普通重启会保留语义搜索。已有自定义 `COMPOSE_FILE` 时脚本保留原值，此时可执行下方第一行临时切换。普通 `compose.yaml` 默认只用关键词。

```sh
export COMPOSE_FILE=compose.yaml:compose.local.yaml
docker compose ps
docker compose exec ollama ollama list
```

The bundled Ollama uses its native `/api/embed` endpoint with four CPU threads by default. Set `PMIND_OLLAMA_THREADS` to a positive integer in `.env` and recreate the app to tune for your hardware. Changing the thread count or upgrading the bundled service from v0.2.0 reuses vectors for the same model. To switch back to base Compose, remove the script's `COMPOSE_FILE` line and unset any shell override before recreating the app.

内置 Ollama 使用原生接口，默认 4 个 CPU 线程。在 `.env` 里设置正整数 `PMIND_OLLAMA_THREADS` 后运行 `docker compose up -d app` 即可调整。仅修改线程数或从 v0.2.0 升级内置服务时，同模型的向量可以复用。回到基础配置前，删除脚本添加的 `COMPOSE_FILE` 行并取消终端中同名变量，再重新创建应用。

**Upgrade from 0.1 / 已有实例升级**. Back up the database and keep the original .env and volume. The local script applies the idempotent migration. For an existing remote or keyword-only deployment run `sh scripts/upgrade-search.sh && sh scripts/upgrade-team.sh && sh scripts/upgrade-performance.sh` with the database running, then rebuild the app. Restore pre-0.2 dumps before applying this migration to the restored database. Never use down -v to upgrade.

升级前请备份并保留 .env 和数据卷。已有实例在数据库运行时执行 `sh scripts/backup.sh "$HOME/before-search.dump"`。本机模式脚本自动升级。其他模式请先执行 `sh scripts/upgrade-search.sh && sh scripts/upgrade-team.sh && sh scripts/upgrade-performance.sh`，再执行 `docker compose up -d --build app`。如果恢复的是旧版备份，先把 PMIND_DB 指向恢复后的数据库，再执行迁移。

## Optional provider / 自选向量服务

Use the base Compose file only. Set the following in the private .env and recreate the application. A compatible provider accepts a list of input texts at an [embeddings endpoint](https://docs.ollama.com/api/openai-compatibility) and returns data with index and embedding. Sending content to a remote endpoint requires an explicit project UUID list. Never commit secrets.

仅使用基础 compose.yaml 时，可在本地 .env 选择兼容的向量接口，重新启动应用。**远程服务会收到允许项目中的原始记录、规则标题和正文（包括历史及未确认版本），以及用户输入的非关键词查询。** 只填获准外发的项目 UUID，逗号分隔。清空项目列表即可停用。密钥仅存放在部署环境。

```dotenv
PMIND_EMBED_URL=https://example.org/v1/embeddings
PMIND_EMBED_MODEL=your-embedding-model
PMIND_EMBED_PROJECTS=11111111-1111-4111-8111-111111111111
PMIND_EMBED_KEY=
PMIND_EMBED_MIN_SCORE=0.45
```

Use a new model identifier when replacing weights. Changing the provider or model name triggers reindexing. Local HTTP is restricted to localhost, loopback, ollama or host.docker.internal. An asterisk for all projects is accepted only for these local names. Remote deployments require HTTPS. Only one embedding configuration per instance is supported.

## Behavior / 行为

- `keyword` is literal, case-insensitive substring matching. No query is sent to the embedding provider. An empty query lists recent items.
- `semantic` compares the query with overlapping 700-character chunks using exact pgvector cosine distance in the selected project. A linked source can retrieve its rule. The threshold is configurable from 0 to 1. Similarity alone never confirms a rule.
- `hybrid` is the default when enabled. It combines literal and semantic ranks using [RRF](https://github.com/pgvector/pgvector#hybrid-search) with k=60. Original records and versions are ranked separately. Superseded and rejected rules remain in history.
- Writes queue indexing in the same transaction. Keyword matches are immediate. Failed jobs retry after 30 seconds. Semantic requests without a usable vector fall back to keywords. Check search_mode for what ran and semantic_status for index readiness. Refresh after indexing.
- Web、CLI、MCP 共用检索接口。关键词检索不发送查询词。混合检索合并关键词和语义结果。原文从数据库读取，规则状态以人工审核为准。模型不可用时可继续按关键词搜索。索引期间结果可能不完整，稍后刷新。切换模型请使用新名称，触发重新索引。
- Exact vector scans scale with the project's indexed chunks. Benchmark on your corpus before high-volume use. See the [multi-project benchmark](../bench/README.md) for latency by mode, concurrency, resource limits and test data.

```sh
pmind search '删除账户后还能查到购买记录吗' --mode hybrid --json
pmind search '历史订单' --mode keyword
pmind search '注销后订单还在吗' --mode semantic --offset 0
```

`sh tests/check-search.sh` exercises the pipeline with isolated deterministic providers for the Ollama and OpenAI-compatible protocols. It also checks project tokens, original source links, malformed responses and recovery. `tests/semantic.py` can also run against an empty, disposable local-model server using PMIND_URL and PMIND_SETUP_SECRET. Never point it at a real deployment.

## 已有实例增加检索索引

从已有团队管理功能的版本升级时，在原部署目录备份数据库，更新代码后执行 `sh scripts/upgrade-performance.sh`，成功后运行 `docker compose up -d --build`。新部署会自动创建索引。脚本使用与备份相同的目标库核对逻辑。若并发建索引被中断，请让数据库管理员核实 `search_model_queue` 的状态并处理无效索引，再重新执行脚本。

查询通过项目和模型索引判断是否有未处理的原文。单段直接计算精确余弦距离，多段保留最佳匹配。关键词、语义及混合搜索的权限、阈值和排序规则不变。

后台任务在同一项目内每批最多处理 8 条短文本。长文按原分段方式单独处理。批量请求无效时会尝试逐条计算，仍失败的记录按原策略延迟重试。已有项目轮流处理，约每两秒重新检查空闲项目。模型服务响应较慢时，实际间隔可能更长。
