mod device;
mod mcp;
mod output;

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use output::{Matches, Record, Reply, Version};
use reqwest::{Client, Url, redirect::Policy};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use std::{env, fs, io::Write, time::Duration};
use uuid::Uuid;

#[derive(Parser)]
#[command(
    version,
    about = "Query ProjectMind from the bound repository directory"
)]
struct Cli {
    /// Emit the API response with source links as JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}
#[derive(Clone, Copy, clap::ValueEnum, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
enum SearchMode {
    Keyword,
    Hybrid,
    Semantic,
}

#[derive(clap::Args, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct Search {
    /// Omit the query for recent results
    #[arg(default_value = "")]
    #[serde(default)]
    q: String,
    /// Defaults to hybrid when configured, otherwise keyword
    #[arg(long, value_enum)]
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<SearchMode>,
    /// Skip this many results in each list (page size 50)
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    offset: Option<u32>,
}

#[derive(Subcommand)]
enum Command {
    /// Log in to ProjectMind using the system credential store
    Login {
        #[arg(long)]
        server: Option<String>,
    },
    /// Forget managed workspaces and revoke credentials
    Logout,
    /// Show the workspace selected for this directory
    Status,
    /// Choose a project, or pass both flags for legacy binding
    Init {
        #[arg(long)]
        server: Option<String>,
        #[arg(long, requires = "server", conflicts_with = "allow_add")]
        project: Option<Uuid>,
        #[arg(long)]
        allow_add: bool,
    },
    /// Search current and pending rules and original records
    Search(Search),
    /// Ask the configured project model and return original evidence
    Ask { question: String },
    /// Append a verbatim record
    Add {
        #[arg(required_unless_present = "stdin", conflicts_with = "stdin")]
        text: Option<String>,
        /// Read UTF-8 text from stdin, including any final newline
        #[arg(long)]
        stdin: bool,
        #[arg(long)]
        source: Option<String>,
    },
    /// Read one original record
    Source { id: Uuid },
    /// Read all versions for an exact rule title
    History { title: String },
    /// Serve MCP via stdio (read-only by default)
    Mcp {
        #[arg(long)]
        allow_add: bool,
    },
}

const CONFIG: &str = ".projectmind/config.toml";
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    server: String,
    project: Uuid,
}

fn origin(server: &str) -> Result<String> {
    let url = Url::parse(server).context("Expected a ProjectMind server URL")?;
    let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    ensure!(
        (url.scheme() == "https" || (url.scheme() == "http" && local))
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none(),
        "Use an HTTPS server origin without credentials or path (HTTP allowed on localhost)"
    );
    Ok(url.origin().ascii_serialization())
}

impl Binding {
    fn manual() -> Result<(Self, String)> {
        let directory = fs::symlink_metadata(".projectmind")
            .context("Run pmind init in this directory first")?;
        let file = fs::symlink_metadata(CONFIG).context("Missing .projectmind/config.toml")?;
        ensure!(
            directory.is_dir() && file.is_file(),
            "Expected regular binding files. Refusing a symlink"
        );
        let config = fs::read_to_string(CONFIG)?;
        let binding: Binding = toml::from_str(&config)
            .map_err(|_| anyhow::anyhow!("Invalid .projectmind/config.toml"))?;
        // Construct the destination from the trusted environment, never from the repository.
        let trusted = origin(
            &env::var("PMIND_SERVER").context("Set PMIND_SERVER to the trusted server origin")?,
        )?;
        ensure!(
            origin(&binding.server)? == trusted,
            "Repository server does not match PMIND_SERVER"
        );
        let token =
            env::var("PMIND_TOKEN").context("Set PMIND_TOKEN to a single-project agent token")?;
        ensure!(!token.trim().is_empty(), "Empty PMIND_TOKEN");
        Ok((
            Self {
                server: trusted,
                project: binding.project,
            },
            token,
        ))
    }

    fn init(server: String, project: Uuid) -> Result<()> {
        let binding = Self {
            server: origin(&server)?,
            project,
        };
        fs::create_dir_all(".projectmind")?;
        ensure!(
            !fs::symlink_metadata(".projectmind")?.is_symlink(),
            "Refusing to bind through a symlink"
        );
        fs::File::create_new(CONFIG)
            .context("Cannot create .projectmind/config.toml (already bound?)")?
            .write_all(toml::to_string(&binding)?.as_bytes())?;
        Ok(())
    }
}

#[derive(Clone)]
struct Api {
    http: Client,
    base: String,
    web: String,
    token: String,
}

impl Api {
    fn load(write: bool) -> Result<Self> {
        device::resolve()?.api(write)
    }
    fn new(trusted: String, project: Uuid, token: String) -> Result<Self> {
        ensure!(!token.trim().is_empty(), "Empty PMIND_TOKEN");
        let http = Client::builder()
            .timeout(Duration::from_secs(20))
            .redirect(Policy::none())
            .build()?;
        Ok(Self {
            http,
            base: format!("{trusted}/api/projects/{project}"),
            web: format!("{trusted}/#/projects/{project}/records"),
            token,
        })
    }
    async fn execute(&self, action: Command) -> Result<Reply> {
        let base = &self.base;
        let request = match &action {
            Command::Ask { question } => self
                .http
                .post(format!("{base}/ask"))
                .timeout(Duration::from_secs(65))
                .json(&serde_json::json!({"question":question})),
            Command::Search(search) => self.http.get(format!("{base}/search")).query(search),
            Command::History { title } => self
                .http
                .get(format!("{base}/versions"))
                .query(&[("title", title)]),
            Command::Source { id } => self.http.get(format!("{base}/records/{id}")),
            Command::Add {
                text,
                source,
                stdin,
            } => {
                let text = if *stdin {
                    std::io::read_to_string(std::io::stdin())?
                } else {
                    text.clone().context("Missing original text")?
                };
                let mut data = serde_json::json!({"text":text});
                if let Some(label) = source {
                    data["source"] = label.clone().into();
                }
                self.http.post(format!("{base}/records")).json(&data)
            }
            _ => anyhow::bail!("Unsupported API operation"),
        };
        let response = request
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(reqwest::Error::without_url)?;
        let status = response.status();
        if matches!(action, Command::Ask { .. }) && !status.is_success() {
            anyhow::bail!(
                "{}",
                match status.as_u16() {
                    401 => "授权已过期，请重新运行 pmind init",
                    403 => "AI 问答未启用或无权访问该项目",
                    422 => "没有足够的原文依据，请用 pmind search 检索关键词",
                    502 => "模型未返回可核对的答案，请用 pmind search 查原文",
                    _ => "AI 问答失败，请检查项目配置、问题长度和凭据",
                }
            );
        }
        ensure!(
            status.as_u16() != 401,
            "ProjectMind HTTP {status}. 凭据失效，请重新运行 pmind init 或更新令牌。"
        );
        ensure!(
            status.is_success(),
            "ProjectMind HTTP {status}. Check project binding, token and permissions."
        );
        let mut reply = match action {
            Command::Search(search) => {
                let mut matches = response.json::<Matches>().await?;
                matches.set_context(&search);
                Reply::Search(matches)
            }
            Command::Ask { .. } => Reply::Answer(response.json().await?),
            Command::History { .. } => Reply::History(response.json::<Vec<Version>>().await?),
            _ => Reply::Record(response.json::<Record>().await?),
        };
        reply.link_evidence(&self.web)?;
        Ok(reply)
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Login { server } => device::login(server).await,
        Command::Logout => device::logout().await,
        Command::Status => {
            device::resolve()?.status();
            Ok(())
        }
        Command::Init {
            server: Some(server),
            project: Some(project),
            ..
        } => Binding::init(server, project),
        Command::Init {
            server, allow_add, ..
        } => device::init(server, allow_add).await,
        Command::Mcp { allow_add } => mcp::serve(Api::load(allow_add)?, allow_add).await,
        command => {
            let result = Api::load(matches!(command, Command::Add { .. }))?
                .execute(command)
                .await?;
            if cli.json {
                println!("{}", serde_json::to_string(&result)?);
            } else {
                // Escape terminal controls only for display. JSON retains the original text.
                let mut stdout = std::io::stdout().lock();
                for ch in result.to_string().chars() {
                    if ch.is_control() && !matches!(ch, '\n' | '\t') {
                        write!(stdout, "{}", ch.escape_default())?;
                    } else {
                        write!(stdout, "{ch}")?;
                    }
                }
            }
            Ok(())
        }
    }
}
