# pmind CLI & MCP

在 ProjectMind 源码根目录运行 `cargo install --locked --path crates/cli`。随后进入要绑定的业务仓库根目录，在 Web 项目页取得项目 UUID 和单项目 Agent 令牌。建议先用只读令牌。

## 绑定与查询

用可信的本机环境或密钥管理器注入 `PMIND_TOKEN`。不要使用 Web 登录会话，也不要把令牌写入仓库、命令参数或聊天记录。独立核对服务器地址，禁止从陌生仓库自动加载环境变量。

```sh
export PMIND_SERVER=http://127.0.0.1:8080
pmind init --server "$PMIND_SERVER" --project 11111111-1111-4111-8111-111111111111
pmind search '退款'
pmind search --json
pmind history '退款期限' --json
pmind source 22222222-2222-4222-8222-222222222222 --json
```

替换示例地址、项目和记录 UUID。远程地址使用 HTTPS，仅本机支持 HTTP。地址不带路径、查询参数或凭据。初始化只创建当前目录的 `.projectmind/config.toml`，保存服务器地址和项目 UUID，已有绑定不会被覆盖。其他命令均从该目录启动。服务地址必须与 `PMIND_SERVER` 相符，客户端不跟随重定向。服务器逐次校验令牌所属项目和权限。

`search` 省略关键词时返回最近结果。仅 `active` 已生效，`pending` 仍待确认。`history` 按完整规则标题查询，也会列出已替代、已驳回版本。原文附有记录链接。终端会转义控制符，逐字处理请读取 JSON 的 `text`。

追加需要项目写入权限及允许追加的令牌。多行或敏感内容用标准输入，可保留文件末尾的换行。

```sh
pmind add '退款期限调整为15天。' --source '会议纪要' --json
pmind add --stdin --source '邮件原文' --json < message.txt
```

## MCP 与 Skills

在 MCP 客户端中设置命令 `pmind`、参数 `["mcp"]`、工作目录为已绑定的仓库根目录，并安全传入上述两个环境变量。每个工作目录独立启动一个进程。更改绑定后重启。标准输出仅传输 MCP 消息。

| 工具 | 参数 | 结果 |
| --- | --- | --- |
| search | q 可省略 | records 和 versions |
| source | id | 原文记录 |
| history | title | versions 数组，含原文 |
| add | text、可选 source | 新记录，仅 `pmind mcp --allow-add` 启用 |

工具同时返回可读文本和结构化数据。可按客户端的安装方式加载 [查证规则](../../skills/projectmind/SKILL.md) 和 [追加原文](../../skills/projectmind-add/SKILL.md)。追加记录不发布规则。
