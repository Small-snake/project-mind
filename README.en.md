# ProjectMind · Self-hosted knowledge base for multiple projects

**Deploy once with Docker. Give each teammate one account and assign a role in each project.**

Keep requirements, business rules and original discussions on one internal site. Team members see only the projects they belong to. Every search stays in the selected project, even for users who belong to several. Adding a project takes a few clicks in the web UI.

[简体中文](README.md) · [Search settings](docs/search.md) · [CLI & MCP](crates/cli/README.md) · [HTTP API](docs/api.md) · [Apache-2.0](LICENSE)

## Deploy with one script

On the host, install Git, Docker with Compose v2, a POSIX shell and OpenSSL. Run these commands once for the whole team.

```sh
git clone https://github.com/Small-snake/project-mind.git
cd project-mind
sh scripts/local-search.sh
```

The script generates local credentials, starts PostgreSQL, builds the web app and API, and downloads a local embedding model of about 639 MB. The first run needs internet access. The model runs locally without an API key. No host installation of Rust, Node.js or PostgreSQL is required.

1. Open [localhost:8080](http://127.0.0.1:8080) on the host. Use `PMIND_SETUP_SECRET` from the private `.env` file to create the first administrator.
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

## Connect a coding agent

From your business repository, run `sh ~/project-mind/scripts/cline.sh` if the checkout is at that path. The launcher prompts for the server, project ID and token. It enables read-only ProjectMind tools for one Cline CLI session. Use a company-approved model because Cline can send retrieved text to its provider. [Cline and optional OpenAI-compatible web Q&A](docs/cline.md)

Create a read-only token in **访问令牌** (Access tokens), copy the project ID and follow the [CLI & MCP guide](crates/cli/README.md) to bind a repository. Each token belongs to one project. Removing a member revokes their tokens for that project.

## Other deployment options

For a fresh keyword-only install, replace the local search script with `sh scripts/configure.sh` followed by `docker compose up -d --build`. For later restarts, run `docker compose up -d` from the same directory. Preserve the original `.env` and database volume. Back up before upgrading. Running `docker compose down -v` deletes the volumes.

[Backup and restore](docs/operations.md) · [Upgrades and model providers](docs/search.md) · [Read sources](skills/projectmind/SKILL.md) · [Capture quotes](skills/projectmind-add/SKILL.md)
