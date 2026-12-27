# ProjectMind 项目知识库

[English](README.md) · [CLI 与 MCP](crates/cli/README.md) · [接口](docs/api.md) · [Apache 2.0](LICENSE)

把和 PM 敲定的原话记下来。以后查规则时，能看到谁在什么时候记了什么，哪一条已经被改过。多个项目共用一套服务，成员、令牌、原文和规则按项目隔离。

![退款期限与产品评审会原话](docs/assets/project.png)

## 从 GitHub 启动

准备 Docker Compose v2 或更高版本、POSIX Shell 和 OpenSSL。首次启动需要编译 Rust 和前端。

```sh
git clone https://github.com/Small-snake/project-mind.git
cd project-mind
sh scripts/configure.sh
docker compose up -d --build
```

打开 [本机知识库](http://127.0.0.1:8080)，用本地 `.env` 里的 `PMIND_SETUP_SECRET` 创建首个管理员。配置文件只在本机保存。端口被占用时修改 `PMIND_PORT`。已有数据库卷不能直接替换密码配置。

## 启用本地语义检索

在项目根目录运行 `sh scripts/local-search.sh` 可代替前面两条初始化和启动命令。它会在 Docker 内下载 Qwen3 Embedding 0.6B，后台索引已有原文与规则，无需模型密钥。脚本会在 `.env` 中保存本地模式，后续可以直接使用 `docker compose up -d`。已有自定义 `COMPOSE_FILE` 时会保留原值，请按脚本提示启动。已有实例请先备份。

例子：录入「PM 确认用户注销账号后，历史订单仍然保留。」等索引完成，输入「删除账户后还能查到购买记录吗」。选择混合或语义搜索，查看匹配原话。也可以切换至关键词搜索对照。

[升级、云端配置及检索原理](docs/search.md)

## 用两个项目试用

1. 新建「商城」和「酒店」。分别记录「退款只支持全额，7天内可以申请」和「退款期限30天」。
2. 在商城点击「基于原话建规则」，将「退款期限」和「退款范围」分别发布，同一条原话可以多次引用。
3. 新增「期限改成15天，其他不变」。对「退款期限」提出更正，在「待确认」中核对原话并批准。
4. 查看版本历史。商城的期限变成 15 天，全额退款仍引用第一条。切回酒店仍是 30 天。

## 接入 AI 工具

从项目页复制项目 ID，在「访问令牌」中生成只读令牌。按 [CLI 与 MCP 指南](crates/cli/README.md) 绑定代码仓库，使用 `pmind mcp`。每个项目单独配置令牌。读取用 [查证 Skill](skills/projectmind/SKILL.md)，写入用 [追加原话 Skill](skills/projectmind-add/SKILL.md)。

默认只用关键词。启用向量模型后支持混合和语义搜索，服务端返回匹配依据，暂不自动生成答案。MCP 返回引文和链接，第三方客户端决定最终展示及发给模型的内容。

## 部署边界

单公司自托管，角色分为读者、贡献者、维护者。管理员加入项目会留审计记录。服务器与数据库运维方需要受信任，互不信任的客户请使用独立实例。默认只监听本机，团队访问请配置 HTTPS 反向代理和请求限流。

[备份、恢复及测试](docs/operations.md)。Web 会话有效期 12 小时，项目令牌 90 天。移除成员会撤销对应项目令牌。用 `docker compose down` 停止服务，保留数据卷。切勿在有数据的环境使用 `down -v`。
