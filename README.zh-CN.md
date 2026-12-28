# ProjectMind 团队部署指南

[返回首页](README.md) · [项目角色与隔离示例](README.md#项目与用户权限) · [English](README.en.md)

一个团队选一台长期运行的服务器，部署一次。所有成员通过浏览器访问同一个地址。新项目和新成员都在网页里添加，成员电脑无需安装数据库或模型。

## 1. 选择一种部署方式

在服务器上准备 Git、Docker（含 Compose v2）、POSIX Shell 和 OpenSSL。首次构建需要能访问 GitHub、Docker 镜像仓库、npm 和 Rust 依赖仓库。本地语义检索还需要下载 Ollama 模型。

```sh
git clone https://github.com/Small-snake/project-mind.git
cd project-mind
```

**推荐使用本地语义检索**，同时支持关键词、语义和混合搜索。项目文本在本机计算向量，无需云端密钥。

```sh
sh scripts/local-search.sh
```

**如果只需要关键词检索**，首次部署时改用以下两条命令，跳过模型下载。

```sh
sh scripts/configure.sh
docker compose up -d --build
```

检查服务状态。首次启动成功且还没创建管理员时，接口返回 `{"initialized":false}`。

```sh
docker compose ps
curl -fsS http://127.0.0.1:8080/api/status
```

如果 8080 已占用，先执行 `sh scripts/configure.sh`，在 `.env` 中修改 `PMIND_PORT`，再运行所选的部署命令。后面的地址和代理端口也要一起改。

## 2. 创建管理员并开放内网访问

先由部署者在服务器本机打开 [初始化页面](http://127.0.0.1:8080)，从 `.env` 读取 `PMIND_SETUP_SECRET`，创建首个管理员。没有桌面的服务器可以从自己的电脑建立临时 SSH 隧道，将下方用户名和主机名换成实际值。

```sh
ssh -N -L 18080:127.0.0.1:8080 user@your-server
```

保持终端打开，在自己的电脑访问 [http://127.0.0.1:18080](http://127.0.0.1:18080) 完成初始化，随后关闭隧道。

团队长期访问时，使用公司已有的内网域名和 HTTPS 证书。在部署主机上将反向代理的上游设为 `http://127.0.0.1:8080`，转发整个站点（含 `/api/`）并配置请求限流。只向同事提供内网网址和各自账号。保管好 `.env`，数据库和模型服务无需对外开放。

## 3. 分配项目权限

| 操作 | 谁来做 | 网页入口 |
| --- | --- | --- |
| 开通员工账号 | 系统管理员 | 创建用户 → 创建账号 |
| 建立项目 | 系统管理员 | 全部项目 → 新建项目。创建者自动成为维护者 |
| 授权已有账号 | 项目维护者 | 项目成员 → 添加成员 → 选择项目角色 |
| 调整权限或移除成员 | 项目维护者 | 项目成员 → 该成员右侧的角色下拉框 |
| 给工具单独授权 | 对应项目成员 | 访问令牌 → 创建令牌。默认只读，令牌只显示一次 |

每个项目至少保留一位维护者。调岗时，在原项目移除成员，再到新项目分配角色。移除操作会撤销原项目令牌，不影响其他项目的授权。

上线前用普通账号完成[两账号隔离验证](README.md#用两个账号验证隔离)。系统管理员可查看所有项目名称，并能以维护者身份加入项目，不适合用来模拟普通成员。

有自己的模型服务时，参考 [Cline CLI 和网页 AI 问答配置](docs/cline.md)。开发者的项目令牌与模型 API Key 分开管理。

## 4. 重启、备份与更新

在原部署目录执行。首次本地语义部署会把启动方式保存到 `.env`。如果已有自定义 `COMPOSE_FILE`，请按[检索配置](docs/search.md)选择对应的配置文件。

| 需要做什么 | 命令 |
| --- | --- |
| 查看状态 | `docker compose ps` |
| 查看应用日志 | `docker compose logs --tail 100 app` |
| 停止并保留数据 | `docker compose down` |
| 重新启动 | `docker compose up -d` |

本地语义版更新前，先备份所有项目。保留原来的 `.env` 和数据库卷。

```sh
sh scripts/backup.sh "$HOME/projectmind-$(date +%Y%m%d-%H%M%S).dump" &&
git pull --ff-only &&
sh scripts/local-search.sh
```

**不要执行 `docker compose down -v`，它会删除数据卷。** 备份不含会话和令牌。恢复到新库后需要重新签发令牌。[恢复流程](docs/operations.md) · [旧版、关键词版和外部模型升级](docs/search.md)
