//! Local authorization for the interactive CLI. Repository files never choose a
//! saved credential. A binding belongs to one account and one canonical checkout.
use super::*;
use serde_json::json;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

#[derive(Default, Serialize, Deserialize)]
struct Device {
    #[serde(default)]
    server: String,
    #[serde(default)]
    user: String,
    session: Option<Uuid>,
    #[serde(default)]
    workspaces: Vec<Workspace>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Workspace {
    root: PathBuf,
    project: Uuid,
    name: String,
    credential: Uuid,
    write: bool,
    #[cfg(unix)]
    identity: (u64, u64),
}
#[cfg(unix)]
fn identity(root: &Path) -> Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = root.metadata()?;
    Ok((meta.dev(), meta.ino()))
}
impl Device {
    fn load() -> Result<Self> {
        let path = state_path()?;
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        ensure!(fs::symlink_metadata(&path)?.is_file(), "拒绝读取链接配置");
        Ok(serde_json::from_slice(&fs::read(path)?)?)
    }
    fn save(&self) -> Result<()> {
        write_json(&state_path()?, self)
    }
    fn find(&self, cwd: &Path) -> Result<Option<&Workspace>> {
        for dir in cwd.canonicalize()?.ancestors() {
            if let Some(ws) = self.workspaces.iter().find(|w| w.root == dir) {
                #[cfg(unix)]
                ensure!(
                    identity(dir)? == ws.identity,
                    "目录已替换，请重新运行 pmind init"
                );
                return Ok(Some(ws));
            }
            if dir.join(".git").try_exists()? || dir.join(CONFIG).try_exists()? {
                break;
            }
        }
        Ok(None)
    }
}

fn home() -> Result<PathBuf> {
    env::home_dir().context("无法识别用户目录")
}
fn state_path() -> Result<PathBuf> {
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or(home()?.join(".config"));
    Ok(config.join("projectmind/device.json"))
}
fn write_json(path: &Path, data: &impl Serialize) -> Result<()> {
    let dir = path.parent().context("invalid path")?;
    fs::create_dir_all(dir)?;
    let mut tmp = NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(tmp.as_file_mut(), data)?;
    writeln!(tmp)?;
    tmp.persist(path)?;
    Ok(())
}

fn prompt(text: &str) -> Result<String> {
    eprint!("{text}");
    std::io::stderr().flush()?;
    let mut line = String::new();
    ensure!(std::io::stdin().read_line(&mut line)? > 0, "已取消");
    Ok(line.trim().into())
}
fn client() -> Result<Client> {
    Ok(pmind_http::builder()
        .map_err(anyhow::Error::msg)?
        .timeout(Duration::from_secs(15))
        .build()?)
}

#[derive(Deserialize)]
struct Me {
    username: String,
    projects: Vec<Project>,
}
#[derive(Deserialize)]
struct Project {
    id: Uuid,
    name: String,
    role: String,
}
#[derive(Deserialize)]
struct Issued {
    token: String,
}

async fn sign_in(device: &mut Device, server: Option<String>) -> Result<String> {
    let server = match server {
        Some(s) => s,
        None if !device.server.is_empty() => device.server.clone(),
        None => {
            let text = prompt("知识库地址 [http://127.0.0.1:8080]：")?;
            if text.is_empty() {
                "http://127.0.0.1:8080".into()
            } else {
                text
            }
        }
    };
    let server = origin(&server)?;
    let user = prompt("用户名：")?;
    ensure!(
        device.workspaces.is_empty() || (device.server == server && device.user == user),
        "切换服务器或账号前请先 pmind logout"
    );
    let password = rpassword::prompt_password(format!("登录 {server} 的密码："))?;
    let res = client()?
        .post(format!("{server}/api/login"))
        .json(&json!({"username":user,"password":password}))
        .send()
        .await?;
    ensure!(
        res.status().is_success(),
        "登录失败，请检查地址、用户名和密码"
    );
    let session = res.json::<Issued>().await?.token;
    let id = Uuid::new_v4();
    if let Err(e) = vault::save(id, &session) {
        revoke(&server, &session).await;
        return Err(e);
    }
    let old = device.session.replace(id);
    let previous = std::mem::replace(&mut device.server, server);
    device.user = user;
    if let Err(err) = device.save() {
        discard(&device.server, id).await;
        return Err(err);
    }
    if let Some(old) = old {
        discard(&previous, old).await
    }
    Ok(session)
}
pub async fn login(server: Option<String>) -> Result<()> {
    let mut d = Device::load()?;
    sign_in(&mut d, server).await?;
    eprintln!("已登录 {}。进入业务仓库运行 pmind init。", d.user);
    Ok(())
}
async fn revoke(server: &str, token: &str) -> bool {
    let Ok(http) = client() else { return false };
    http.post(format!("{server}/api/logout"))
        .bearer_auth(token)
        .json(&json!({}))
        .send()
        .await
        .is_ok_and(|r| r.status().is_success() || r.status().as_u16() == 401)
}
async fn discard(server: &str, id: Uuid) {
    let revoked = match vault::read(id) {
        Ok(token) => revoke(server, &token).await,
        Err(_) => false,
    };
    if !revoked {
        eprintln!("服务器未确认撤销，请在网页核对令牌。")
    }
    if vault::remove(id).is_err() {
        eprintln!("请检查系统凭据管理器中的 ProjectMind 项。")
    }
}
pub async fn logout() -> Result<()> {
    let d = Device::load()?;
    Device::default().save()?;
    for id in d
        .session
        .into_iter()
        .chain(d.workspaces.into_iter().map(|w| w.credential))
    {
        discard(&d.server, id).await;
    }
    eprintln!("已退出，已清除本机项目绑定。");
    Ok(())
}

pub async fn init(server: Option<String>, write: bool) -> Result<()> {
    ensure!(
        !manual_env(),
        "请先清除 PMIND_SERVER 和 PMIND_TOKEN，再使用交互绑定"
    );
    let root = env::current_dir()?.canonicalize()?;
    let http = client()?;
    let mut d = Device::load()?;
    if let Some(s) = &server {
        ensure!(
            d.server.is_empty() || origin(s)? == d.server,
            "请先 pmind logout 再切换服务器"
        );
    }
    let mut session = match d.session.and_then(|id| vault::read(id).ok()) {
        Some(token) => token,
        None => sign_in(&mut d, server).await?,
    };
    let url = format!("{}/api/me", d.server);
    let mut response = http.get(&url).bearer_auth(&session).send().await?;
    if response.status().as_u16() == 401 {
        session = sign_in(&mut d, None).await?;
        response = http.get(url).bearer_auth(&session).send().await?;
    }
    let me = response.error_for_status()?.json::<Me>().await?;
    ensure!(me.username == d.user, "账号不一致，请重新登录");
    let projects: Vec<_> = me
        .projects
        .into_iter()
        .filter(|p| {
            matches!(p.role.as_str(), "maintainer" | "contributor")
                || (!write && p.role == "reader")
        })
        .collect();
    ensure!(!projects.is_empty(), "没有可绑定的项目，请联系维护者授权。");
    eprintln!("{} · {}\n绑定目录 {}", d.server, d.user, root.display());
    for (i, p) in projects.iter().enumerate() {
        eprintln!("  {}. {}", i + 1, p.name)
    }
    let n = prompt(if write {
        "选择项目编号（允许追加原话）："
    } else {
        "选择项目编号（只读）："
    })?
    .parse::<usize>()
    .context("请输入项目编号")?;
    let p = projects.get(n.wrapping_sub(1)).context("项目编号无效")?;
    #[cfg(unix)]
    let identity = identity(&root)?;
    let key = http
        .post(format!("{}/api/projects/{}/tokens", d.server, p.id))
        .bearer_auth(&session)
        .json(&json!({"name":"pmind CLI","write":write}))
        .send()
        .await?
        .error_for_status()?
        .json::<Issued>()
        .await?;
    let credential = Uuid::new_v4();
    if let Err(e) = vault::save(credential, &key.token) {
        revoke(&d.server, &key.token).await;
        return Err(e);
    }
    let old = d
        .workspaces
        .iter()
        .find(|w| w.root == root)
        .map(|w| w.credential);
    d.workspaces.retain(|w| w.root != root);
    d.workspaces.push(Workspace {
        #[cfg(unix)]
        identity,
        root,
        project: p.id,
        name: p.name.clone(),
        credential,
        write,
    });
    if let Err(e) = d.save() {
        discard(&d.server, credential).await;
        return Err(e);
    }
    if let Some(id) = old {
        discard(&d.server, id).await
    }
    eprintln!(
        "已绑定「{}」。运行 pmind search 关键词 即可查原话。",
        p.name
    );
    Ok(())
}

// Status, CLI requests and MCP must choose exactly the same target before
// opening the credential store or sending a request.
pub enum Target {
    Manual(Binding, String),
    Managed {
        server: String,
        user: String,
        workspace: Workspace,
    },
}

fn manual_env() -> bool {
    env::var_os("PMIND_TOKEN").is_some() || env::var_os("PMIND_SERVER").is_some()
}

pub fn resolve() -> Result<Target> {
    let d = Device::load()?;
    let workspace = d.find(&env::current_dir()?)?;
    if manual_env() {
        ensure!(
            workspace.is_none(),
            "本机项目绑定与手动环境变量冲突。请清除 PMIND_SERVER 和 PMIND_TOKEN，或在未绑定的目录使用手动模式。"
        );
        let (binding, token) = Binding::manual()?;
        return Ok(Target::Manual(binding, token));
    }
    let workspace = workspace
        .context("未绑定，请在业务仓库运行 pmind init")?
        .clone();
    Ok(Target::Managed {
        server: origin(&d.server)?,
        user: d.user,
        workspace,
    })
}

impl Target {
    pub fn status(&self) {
        match self {
            Self::Manual(b, _) => {
                println!("手动 · {} · {} · 权限由项目令牌决定", b.server, b.project)
            }
            Self::Managed {
                server,
                user,
                workspace: w,
            } => println!(
                "本机 · {} · {} · {} · {} · {}",
                server,
                user,
                w.name,
                w.project,
                if w.write { "允许追加" } else { "只读" }
            ),
        }
    }
    pub fn api(self, write: bool) -> Result<Api> {
        match self {
            Self::Manual(b, token) => Api::new(b.server, b.project, token),
            Self::Managed {
                server,
                workspace: w,
                ..
            } => {
                ensure!(
                    !write || w.write,
                    "当前绑定只读。需要追加原话时，请运行 pmind init --allow-add"
                );
                Api::new(server, w.project, vault::read(w.credential)?)
            }
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod vault {
    use super::*;
    fn entry(id: Uuid) -> Result<keyring::Entry> {
        Ok(keyring::Entry::new("ProjectMind", &id.to_string())?)
    }
    pub fn save(id: Uuid, s: &str) -> Result<()> {
        Ok(entry(id)?.set_password(s)?)
    }
    pub fn read(id: Uuid) -> Result<String> {
        entry(id)?
            .get_password()
            .context("无法读取系统凭据，请检查钥匙串或重新登录")
    }
    pub fn remove(id: Uuid) -> Result<()> {
        Ok(entry(id)?.delete_credential()?)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod vault {
    use super::*;
    use std::process::{Command, Stdio};
    fn run(id: Uuid, op: &str, secret: Option<&str>) -> Result<String> {
        let mut cmd = Command::new("secret-tool");
        cmd.arg(op);
        if op == "store" {
            cmd.arg("--label=ProjectMind");
        }
        let mut proc = cmd
            .args(["service", "ProjectMind", "account", &id.to_string()])
            .stdin(if secret.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .spawn()
            .context("需要系统 Secret Service 和 secret-tool（libsecret-tools）")?;
        if let Some(data) = secret {
            proc.stdin
                .take()
                .context("凭据写入失败")?
                .write_all(data.as_bytes())?
        }
        let output = proc.wait_with_output()?;
        ensure!(
            output.status.success(),
            "系统凭据操作失败，请检查 Secret Service 是否已解锁"
        );
        Ok(String::from_utf8(output.stdout)?.trim().into())
    }
    pub fn save(id: Uuid, s: &str) -> Result<()> {
        run(id, "store", Some(s)).map(|_| ())
    }
    pub fn read(id: Uuid) -> Result<String> {
        run(id, "lookup", None)
    }
    pub fn remove(id: Uuid) -> Result<()> {
        run(id, "clear", None).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(root: &Path) -> Workspace {
        Workspace {
            root: root.canonicalize().unwrap(),
            project: Uuid::new_v4(),
            name: "shop".into(),
            credential: Uuid::new_v4(),
            write: false,
            #[cfg(unix)]
            identity: identity(root).unwrap(),
        }
    }
    #[test]
    fn lookup_stops_at_other_repositories_and_explicit_bindings() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let nested = root.join("src/nested");
        fs::create_dir_all(nested.join("src")).unwrap();
        let mut d = Device {
            workspaces: vec![workspace(root)],
            ..Default::default()
        };
        assert_eq!(
            d.find(&nested).unwrap().unwrap().project,
            d.workspaces[0].project
        );
        fs::write(nested.join(".git"), "gitdir: ../other").unwrap();
        assert!(d.find(&nested.join("src")).unwrap().is_none());
        d.workspaces.push(workspace(&nested));
        assert_eq!(
            d.find(&nested.join("src")).unwrap().unwrap().project,
            d.workspaces[1].project
        );
        fs::create_dir(root.join("src/.projectmind")).unwrap();
        fs::write(root.join("src").join(CONFIG), "").unwrap();
        assert!(d.find(&root.join("src")).unwrap().is_none());
    }
    #[cfg(unix)]
    #[test]
    fn replacing_a_checkout_requires_new_authorization() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("shop");
        fs::create_dir(&root).unwrap();
        let d = Device {
            workspaces: vec![workspace(&root)],
            ..Default::default()
        };
        fs::rename(&root, tmp.path().join("old")).unwrap();
        fs::create_dir(&root).unwrap();
        assert!(d.find(&root).is_err());
    }
}
