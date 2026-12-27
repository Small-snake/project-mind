# ProjectMind

**Project decisions with the original words attached.** A self-hosted knowledge base for teams and their coding agents.

[简体中文](README.zh-CN.md) · [CLI & MCP](crates/cli/README.md) · [HTTP API](docs/api.md) · [Apache 2.0](LICENSE)

When a PM says “change the limit to 15 days, everything else stays the same”, keep the exact message. Replace only the deadline. Later, your team and its agents can retrieve both the new deadline and the unchanged refund policy, each with its own source.

![A published refund rule and its original evidence in ProjectMind](docs/assets/project.png)

## Run locally

Requires Docker Compose v2+, a POSIX shell and OpenSSL. The first build compiles Rust and the web app.

```sh
git clone https://github.com/Small-snake/project-mind.git
cd project-mind
sh scripts/configure.sh
docker compose up -d --build
```

Open [localhost:8080](http://127.0.0.1:8080). Read the generated `PMIND_SETUP_SECRET` in your local `.env` to create the first administrator. Keep this file private. Changing the port is as simple as setting `PMIND_PORT` before startup. Keep the original database passwords for the lifetime of the volume.

The web UI is currently in Chinese. No model key is required. [Search modes and upgrades](docs/search.md) · [Ollama embedding API](https://docs.ollama.com/api/openai-compatibility)

**Want to search by meaning?** Run `sh scripts/local-search.sh` instead of the two setup commands above. This starts a private Ollama container and indexes all projects locally with Qwen3 Embedding 0.6B. The script saves the local Compose files in `.env` for subsequent restarts, preserving any custom `COMPOSE_FILE`. The basic deployment stays keyword-only. Hybrid search combines literal and semantic results using reciprocal rank fusion and displays the original records. It does not generate answers.

## Try two projects

1. In **新建项目**, create Store and Hotel. In Store choose **记录原话** and paste “Only full refunds within 7 days.” Add a separate 30-day policy in Hotel.
2. In Store use **基于原话建规则** twice to publish separate rules for deadline and scope. Record “Change the deadline to 15 days.” Choose **提出更正** on the deadline and attach the new source.
3. In **待确认**, inspect the evidence and approve the proposal. Compare **版本历史** for the deadline with the unchanged full-refund rule. Switch projects to verify that Hotel still has its own policy.

## Connect a repository or MCP client

Install with a current stable Rust toolchain from the ProjectMind checkout.

```sh
cargo install --locked --path crates/cli
cd /path/to/your/business-repo
export PMIND_SERVER=http://127.0.0.1:8080
pmind init --server "$PMIND_SERVER" --project "$PROJECT_UUID"
# Supply PMIND_TOKEN through the local environment or a secret manager.
pmind search refund --json
pmind history "Refund deadline"
```

Replace the UUID placeholder with the project ID copied from the web UI. Create a project token in **访问令牌**. Run `pmind mcp` via stdio in the bound directory with both environment variables set. Tools include `search`, `source` and `history`. Only `pmind mcp --allow-add` with a write-enabled token can append records. See [read](skills/projectmind/SKILL.md) and [capture](skills/projectmind-add/SKILL.md) skills. The third-party client controls what it quotes and sends to its model.

## Operations

- One instance serves one trusted organization. Project roles and PostgreSQL row policies isolate knowledge. Administrators can join projects with an audit trail. Use separate instances for mutually untrusted operators.
- Expose the loopback port through a trusted HTTPS reverse proxy with request limits for team use. Keep PostgreSQL private. Sessions expire after 12 hours and agent tokens after 90 days.
- [Backup, restore and testing](docs/operations.md). Treat backups as sensitive. `docker compose down` preserves the volume. Adding `-v` deletes it.
- Rust with Axum, Tokio, SQLx and rmcp. React + TypeScript. PostgreSQL 17 with pg_trgm and pgvector available. The application image serves the UI and API.
