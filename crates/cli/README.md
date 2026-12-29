# pmind CLI 与通用 MCP 接口

只用网页时无需安装。需要在终端查原话时，在 ProjectMind 源码根目录用当前稳定版 Rust 运行 `cargo install --locked --path crates/cli`。

## 首次绑定业务仓库

进入要绑定的业务仓库根目录，执行以下命令。第一次会提示输入站点地址、用户名和密码，随后按项目名称选编号。远程站点使用 HTTPS，本机默认地址可直接回车。

```sh
pmind init
pmind status
pmind search '退款'
```

每个仓库单独绑定一次。进入已绑定仓库的子目录也能查到对应项目。进入嵌套的其他 Git 仓库时，需要重新绑定。项目令牌有效期 90 天，过期或重新选择项目时再次执行 `pmind init`。

- **追加原话**。贡献者和维护者可以运行 `pmind init --allow-add`，重新选项目。默认绑定只读。原话不会自动成为生效规则。
- **凭据**。macOS 使用钥匙串，Windows 使用系统凭据管理器，Linux 需要已解锁的 Secret Service 和 `secret-tool`（通常由 `libsecret-tools` 提供）。登录会话和项目令牌存放在系统凭据管理器，客户端不保存登录密码。
- **本机绑定**。目录、项目、账户及凭据标识保存在 `~/.config/projectmind/device.json`。设置了绝对路径 `XDG_CONFIG_HOME` 时使用该配置目录。交互绑定不会在业务仓库创建文件。
- **退出**。`pmind login` 可以单独登录同一账号。切换账号或服务器前执行 `pmind logout`，清理这台设备的所有交互绑定并请求撤销凭据。离线时请在网页的「访问令牌」中核对并撤销旧令牌。
- **已有脚本**。手动模式需同时设置 `PMIND_SERVER` 和 `PMIND_TOKEN`。在已有本机绑定的仓库中设置其中任一变量，CLI 和 MCP 都会停止访问。要沿用本机绑定，先执行 `unset PMIND_SERVER PMIND_TOKEN`。要使用脚本，请在没有本机绑定的目录中配置手动模式。用 `pmind status` 核对模式、服务地址和项目 UUID。

## 查询和记录

```sh
pmind search --json
pmind search '退款' --mode keyword --json
pmind search '能退钱吗' --mode semantic --json
pmind search '退款' --mode hybrid --offset 50 --json
pmind history '退款期限' --json
pmind source 22222222-2222-4222-8222-222222222222 --json
pmind ask '历史订单' --json  # 需要管理员开启问答
```

`search` 省略查询词时返回最近结果。输入查询词后，已配置语义检索的服务默认使用混合检索。可用 `--mode keyword` 查原词、`--mode semantic` 查相近说法，或用 `--mode hybrid` 合并两类结果。语义检索未启用或不可用时，服务会使用关键词检索。

JSON 与 MCP 的 `search_mode` 表示实际检索方式。`semantic_status` 为 `disabled`（未启用）、`ready`（已就绪）、`indexing`（建索引中，结果可能不完整）或 `unavailable`（暂时不可用）。旧服务可能省略这些字段。原文、规则每页各最多 50 条。如果 `more` 为 `true`，请保持查询词和模式不变，从默认偏移量 0 起，每次将 `--offset` 增加 50。

仅 `active` 已生效，`pending` 仍待确认。`history` 按完整规则标题查询，也会列出已替代、已驳回版本。原文附有记录链接。终端会转义控制符，逐字处理请读取 JSON 的 `text`。`ask` 引用节选时，JSON 仍保留完整原文。`excerpt_start` 和 `excerpt_end` 按 Unicode 码点从 0 计数，含起点、不含终点。

追加需要项目写入权限及允许追加的令牌。多行或敏感内容用标准输入，可保留文件末尾的换行。

```sh
pmind add '退款期限调整为15天。' --source '会议纪要' --json
pmind add --stdin --source '邮件原文' --json < message.txt
```

## 手动模式（自动化或无系统凭据服务的机器）

在网页「访问令牌」创建单项目令牌，用可信环境或密钥管理器注入 `PMIND_TOKEN`。不要使用网页登录会话，也不要把令牌写进仓库、命令参数或聊天记录。独立核对站点地址，避免从仓库自动加载环境变量。

```sh
export PMIND_SERVER=https://kb.company.com
pmind init --server "$PMIND_SERVER" --project 11111111-1111-4111-8111-111111111111
pmind search '退款'
```

替换示例地址和项目 UUID。此模式在当前目录创建 `.projectmind/config.toml`，只保存服务器地址和项目 UUID。查询时从同一目录启动，服务地址须与 `PMIND_SERVER` 一致。服务器逐次校验令牌所属项目和权限。

## MCP 与 Skills

预留标准 MCP stdio 接口。没有绑定特定 AI 客户端，也不会更改客户端配置。仅在确认客户端能为每个工作目录单独启动进程后再使用，共享后台进程可能继续使用上一个项目的权限。

在 MCP 客户端中设置命令 `pmind`、参数 `["mcp"]`、工作目录为已绑定的仓库根目录，按绑定方式设置环境变量。交互绑定请清除 `PMIND_SERVER` 和 `PMIND_TOKEN`，手动模式才需要安全传入两者。内网 HTTPS 可额外设置 [PMIND_CA_FILE](../../docs/operations.md)。每个工作目录独立启动一个进程。更改绑定后重启。标准输出仅传输 MCP 消息。

| 工具 | 参数 | 结果 |
| --- | --- | --- |
| search | q、mode、offset 均可省略 | records（含 category）、versions（含 conflict）、search_mode、semantic_status、more、chat_enabled |
| source | id | 原文记录 |
| history | title | versions 数组，含原文 |
| add | text、可选 source | 新记录，仅 `pmind mcp --allow-add` 启用 |

工具同时返回可读文本和结构化数据。可按客户端的安装方式加载 [查证规则](../../skills/projectmind/SKILL.md) 和 [追加原文](../../skills/projectmind-add/SKILL.md)。追加记录不发布规则。
