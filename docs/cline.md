# 在 Cline CLI 里用项目知识库

已经用 Cline 写代码的同事只需看第一节。Cline 继续使用你选好的模型，ProjectMind 提供你当前项目的原话和规则。也想在网页里提问时，再由管理员配置第二节。

## 1. 开发者接入 Cline

**先核对 Cline 使用的模型。** 检索结果会进入 Cline 的对话上下文。查公司资料前，请在 Cline 里选公司批准的模型。要切换模型时运行 `cline auth`，选择 OpenAI Compatible，按提示填写公司提供的 Base URL、Model ID 和 API Key。[Cline 模型配置](https://docs.cline.bot/provider-config/openai-compatible)

### 第一次使用

1. 在浏览器登录 ProjectMind，进入你的业务项目。点右上角 **复制项目 ID**。
2. 点 **访问令牌 → 创建令牌**，名称填「Cline」，保持只读。复制令牌并用密码管理器保存，它只显示一次。**不要把令牌发给 AI。**
3. 在终端进入你平时写代码的业务仓库根目录，运行下面的启动命令。假设 ProjectMind 源码放在 `~/project-mind`，其他位置请换成实际路径。

```sh
sh ~/project-mind/scripts/cline.sh
```

脚本依次询问以下内容。

| 提示 | 在哪里找 |
| --- | --- |
| 知识库地址 | 浏览器地址栏里的站点地址，例如 `https://kb.company.com`，不含 `/#/projects/...`。本机默认是 `http://127.0.0.1:8080` |
| 项目 ID | 第一步复制的 UUID，绑定后下次会跳过 |
| 访问令牌 | 第二步创建的项目令牌，粘贴时终端不会显示字符，按回车确认 |

进入 Cline 后可以直接输入这句话。

> 请用 ProjectMind 查当前项目的退款期限。区分已生效规则和待确认信息，逐字引用 PM 原话并附上原文链接。查不到就告诉我，不要猜。

看到 `projectmind__search` 表示 Cline 正在调用知识库。点开原文链接即可核对。工具返回原始记录，最终回复的排版和引述由 Cline 的模型决定。仅用普通的 `cline` 命令启动时不会自动启用此脚本的工具。

### 下次开发

进入同一业务仓库再运行同一条启动命令。换项目时，进入另一个仓库，用对应的项目 ID 和令牌单独绑定。可以用可信终端环境变量 `PMIND_SERVER` 预设地址。不要自动加载业务仓库给出的地址或密钥。

如果还要写入，先在网页创建允许追加原话的令牌，账号需有贡献者或维护者权限。运行 `sh ~/project-mind/scripts/cline.sh --allow-add`，再明确告诉 Cline 哪段文字需要原样保存。写入后核对原文。追加原话不会自动发布规则。

### 开发机需要装什么？

- 使用已配置的 Cline CLI 和 POSIX Shell。已在 Cline CLI 3.0.77 上联调。
- 脚本优先使用已安装的 `pmind`，否则使用本机 Docker 中的 `projectmind:dev` 镜像。如果这台电脑按首页部署过，镜像通常已经存在。Docker 模式只挂载业务仓库的 `.projectmind` 目录，访问本机地址需要 Docker 支持主机网络。
- 如果公司统一部署了服务，在开发机上只需安装客户端。已安装 Rust 时，在 ProjectMind 源码根目录执行 `cargo install --locked --path crates/cli`。也可以用 Docker 在该目录执行 `docker build -t projectmind:dev .`，无需再启动数据库。
- 脚本只为本次前台会话加载 ProjectMind MCP，保留全局配置。它将项目地址和 ID 写入业务仓库的 `.projectmind/config.toml`，令牌放在私有临时目录，正常退出时清理。只在受信任的工作区使用。已有其他 MCP 需要同时使用时，可参考[手动配置](../crates/cli/README.md)和 [Cline MCP 文档](https://docs.cline.bot/mcp/mcp-overview)。
- 如果绑定错了项目，先核对 `.projectmind/config.toml`，将它改名备份后再启动。遇到 403 时核对令牌是否属于该项目、是否过期、账号是否仍有权限。

## 2. 管理员开启网页 AI 问答

ProjectMind 支持 OpenAI 兼容的 Chat Completions 接口。仅使用上面的 Cline 查询功能时可以跳过这一步。

在部署服务器的 ProjectMind 根目录更新源码。保留已有 `.env`，在文件中增加下列设置，替换示例值。

```dotenv
PMIND_CHAT_BASE_URL=https://ai.company.com/v1
PMIND_CHAT_MODEL=your-chat-model
PMIND_CHAT_KEY=
PMIND_CHAT_PROJECTS=11111111-1111-4111-8111-111111111111
```

- Base URL 填公司提供的 API 根地址，服务会追加 `/chat/completions`。独立的内网主机需要 HTTPS。本机 Docker 可用 `http://host.docker.internal:端口/v1`，前提是容器能解析该地址并连到模型。
- 模型名按公司实际提供的 ID 填写。模型需要能按提示返回 JSON。需要认证时在服务器的 `.env` 里填 API Key。不要将密钥写入仓库或发给开发者。
- `PMIND_CHAT_PROJECTS` 填允许使用该模型的项目 UUID，多个用英文逗号分隔。留空关闭问答，不接受星号。开启后该项目的读者也能提问。
- 问答与[语义检索](search.md)分别配置。建议保留首页的本地语义检索，方便用户换种说法提问。只有关键词检索时请用原文中出现过的短语。

在已有部署目录中重新构建并启动应用。

```sh
docker compose up -d --build app
```

刷新授权项目的知识库，点击 **AI 问答**。也可以在已绑定目录用新版客户端运行 `pmind ask '历史订单' --json`。

每次主动提问都会发送问题和当前项目中匹配的材料，最多 8 条，总计最多 18000 个字符。优先使用生效规则及其原文，再补充未关联规则的独立记录。模型只返回参考答案和材料编号，服务端附上对应的原文、来源、时间及记录人。编号无效或缺少依据时不会展示生成的回答。引文可以核对，模型的理解仍可能有误。普通搜索不会调用聊天模型。
