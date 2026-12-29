# ProjectMind · Self-hosted knowledge base for multiple projects

**Deploy once with Docker. Give each teammate one account and assign a role in each project.**

Keep requirements, business rules and original discussions on one internal site. Team members see only the projects they belong to. Every search stays in the selected project, even for users who belong to several. Adding a project takes a few clicks in the web UI.

[简体中文](README.md) · [Private CA and recovery](docs/operations.md) · [Search settings](docs/search.md) · [Search benchmarks](bench/README.md) · [CLI & MCP](crates/cli/README.md) · [HTTP API](docs/api.md) · [Apache-2.0](LICENSE)

Existing installations need a schema upgrade. With the database running, back up first with `sh scripts/backup.sh "$HOME/before-team.dump"`, pull the new code, run `sh scripts/upgrade-team.sh && sh scripts/upgrade-performance.sh` and then `docker compose up -d --build`. New databases initialize automatically.

## Deploy with Docker

On the host, install Git and Docker with Compose v2. Run these commands once for the whole team.

```sh
git clone https://github.com/Small-snake/project-mind.git
cd project-mind
docker compose up -d
```

Compose creates credentials, starts PostgreSQL and builds the application. The first build requires internet access. Keyword search is available immediately without any model or API key.

1. Open [localhost:8080](http://127.0.0.1:8080) on the host. Run `docker compose exec app setup-code` and use its output to create the first administrator. Passwords require at least 8 characters.
2. Choose **新建项目** (New project) for each project and **创建用户** (Create user) for each teammate. The web UI is currently in Chinese.
3. In each project, choose **项目成员 → 添加成员** (Project members → Add member). Enter an existing username and choose a role. New team accounts have no project access until assigned.

For team access, configure an internal HTTPS reverse proxy on the host with request limits and forward the whole site to `http://127.0.0.1:8080`. Share the internal URL with teammates. The default port is reachable only from the host.

## Who can see what?

| Account | Store | Support | Warehouse | Finance |
| --- | --- | --- | --- | --- |
| Lin Yue | Maintainer | Contributor | Reader | Hidden |
| Zhou Hang | Hidden | Hidden | Maintainer | Hidden |

Lin Yue sees three projects. The role on each card applies only to that project.

![Three project cards for one user with reader, maintainer and contributor roles](docs/assets/projects.png)

- **Readers** search and view records, rules, original sources and version history.
- **Contributors** can also capture original text and propose rules.
- **Maintainers** can also publish rules, review changes and manage members.

Members of a project share its knowledge. System administrators can see all project names and must join a project before reading its contents. Joining as a maintainer leaves an audit record. Run separate instances for organizations that do not trust the same operators.

## Verify isolation

1. In Store, record “Orders can be cancelled within 30 minutes of payment.” In Warehouse, record “Orders cannot be cancelled after dispatch.”
2. As Lin, search for `cancel` in each project. Each search should return only the record for that project. Warehouse should offer no write controls.
3. Copy the Store record link and open it as Zhou. Access should be denied. Only Warehouse should appear in Zhou’s project list.

Keyword, semantic and hybrid search follow the same permissions. Rules link back to original records with author, timestamp and source. ProjectMind retrieves evidence. Third-party AI clients control what they quote and send to their models.

## Working with a team

Contributors and maintainers can preview and import up to 20 Markdown, DOCX and text PDF files at once. Browsers extract text locally. Check the preview before committing, particularly for PDFs. Scans require separate OCR. Filter by category to see records and the rules citing them. Differences between active and proposed rules with the same title prompt a review.

Maintainers can inspect project audit entries. Administrators can test a chat model using synthetic material, manage accounts, and review account events. Resetting a password or disabling an account revokes its sessions and project tokens.

## Optional CLI, search and AI answers

Install the CLI using `cargo install --locked --path crates/cli` in this checkout. In your business repository, run `pmind init` and select a project by name. Run `pmind search 'refund'` to find original records. Credentials are kept in the OS credential store. Access is read-only by default. See the [CLI and generic MCP guide](crates/cli/README.md).

For local semantic search run `sh scripts/local-search.sh` to download the embedding model (about 639 MB). Administrators can separately enable [OpenAI-compatible Q&A](docs/chat.md) in **全部项目 → 模型设置** by entering the endpoint and optional API key, clicking **获取模型** (Fetch models), choosing a chat model and selecting specific projects. Questions and matching source text go to the chosen endpoint.

Use `docker compose up -d` for restarts. Preserve the original `.env` if present and the database, bootstrap and settings volumes. Back up before upgrading. Running `docker compose down -v` deletes the volumes.

[Backup and restore](docs/operations.md) · [Upgrades and model providers](docs/search.md) · [Read sources](skills/projectmind/SKILL.md) · [Capture quotes](skills/projectmind-add/SKILL.md)
