import { useEffect, useState } from 'react'
import {
  Settings2,
  UsersRound,
  ScrollText,
  ArrowRight,
  FolderOpen,
  Plus,
  ChevronDown,
  UserPlus,
  LogOut,
  ShieldCheck,
  Library,
  KeyRound,
  Users,
  BookCheck,
  ArrowLeft,
} from 'lucide-react'
import {
  api,
  projectPath,
  roles,
  useAction,
  type User,
  type Project,
} from './api'
import { Brand, ErrorText, LayersArt, Loading, Modal, CopyText } from './ui'
import { Audit, Accounts } from './Team'
import { Knowledge } from './Knowledge'
import { ChatSettings } from './ChatSettings'
import { Settings } from './Settings'

function Credentials({
  setup = false,
  create = false,
}: {
  setup?: boolean
  create?: boolean
}) {
  return (
    <>
      {setup && (
        <label>
          初始化密钥
          <input
            name="secret"
            type="password"
            autoComplete="off"
            required
            placeholder="输入部署时设置的一次性密钥"
          />
        </label>
      )}
      <label>
        用户名
        <input
          name="username"
          autoComplete={create ? 'off' : 'username'}
          required
          placeholder="请输入用户名"
        />
      </label>
      <label>
        密码
        <input
          type="password"
          name="password"
          autoComplete={create || setup ? 'new-password' : 'current-password'}
          minLength={8}
          required
          placeholder="至少 8 个字符"
        />
      </label>
    </>
  )
}

function Login({ setup, done }: { setup: boolean; done: () => void }) {
  const { run, busy, error } = useAction()
  return (
    <main className="auth">
      <div className="cover">
        <Brand />
        <div>
          <h1>项目知识库</h1>
          <p>从团队原话到业务规则，每次变更都有据可查。</p>
        </div>
        <LayersArt />
        <small>
          <ShieldCheck />
          自托管 · 按项目隔离
        </small>
      </div>
      <section>
        <form
          onSubmit={(e) => {
            e.preventDefault()
            const data = Object.fromEntries(new FormData(e.currentTarget))
            run(async () => {
              const { token } = await api<{ token: string }>(
                setup ? '/setup' : '/login',
                data,
              )
              sessionStorage.setItem('session', token)
              done()
            })
          }}
        >
          <h2>{setup ? '初始化工作区' : '登录工作区'}</h2>
          <p>
            {setup
              ? '创建首个管理员账号，开始管理项目和成员。'
              : '使用管理员为你分配的账号登录。'}
          </p>
          {setup && (
            <p>
              在部署机器执行 <code>docker compose exec app setup-code</code>{' '}
              获取密钥。
            </p>
          )}
          <Credentials setup={setup} />
          <ErrorText message={error} />
          <button className="primary" disabled={busy}>
            {setup ? '创建管理员' : '登录'}
            <ArrowRight />
          </button>
        </form>
      </section>
    </main>
  )
}

function Create({
  project,
  close,
  refresh,
}: {
  project: boolean
  close: () => void
  refresh: (id?: string) => Promise<void>
}) {
  const { run, busy, error } = useAction()
  const [success, set] = useState(false)
  return (
    <Modal title={project ? '新建项目' : '创建用户'} busy={busy} close={close}>
      {success ? (
        <>
          <p>账号已创建。请在对应项目的「项目成员」中分配角色。</p>
          <button className="primary" onClick={close}>
            完成
          </button>
        </>
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            const data = Object.fromEntries(new FormData(e.currentTarget))
            run(async () => {
              if (project) {
                const p = await api<Project>('/projects', data)
                await refresh(p.id)
                close()
              } else {
                await api('/users', data)
                set(true)
              }
            })
          }}
        >
          {project ? (
            <label>
              项目名称
              <input required name="name" placeholder="输入项目名称" />
            </label>
          ) : (
            <Credentials create />
          )}
          <ErrorText message={error} />
          <button disabled={busy} className="primary">
            {project ? '创建项目' : '创建账号'}
          </button>
        </form>
      )}
    </Modal>
  )
}

function Workspace({
  me,
  logout,
  refresh,
}: {
  me: User
  logout: () => void
  refresh: (id?: string) => Promise<void>
}) {
  const [hash, setHash] = useState(location.hash)
  const [create, setCreate] = useState('')
  const action = useAction()
  useEffect(() => {
    function change() {
      setHash(location.hash)
      setCreate('')
      window.scrollTo?.(0, 0)
    }
    addEventListener('hashchange', change)
    return () => removeEventListener('hashchange', change)
  }, [])
  const [, , pid, page, id] = hash.split('/')
  const project = me.projects.find(
    (p) => p.id === pid && hash.startsWith('#/projects/'),
  )
  const base = project ? '#' + projectPath(project.id) : '#/'
  const maintainer = project?.role === 'maintainer'
  const joined = !!project && project.role !== 'none'
  const settings = page === 'tokens' || (page === 'members' && maintainer)
  return (
    <div className="shell">
      <aside>
        <Brand />
        {project && (
          <div className="project">
            <FolderOpen />
            <span>{project.name}</span>
            {me.projects.length > 1 && (
              <>
                <ChevronDown />
                <select
                  aria-label="切换项目"
                  value={project.id}
                  onChange={(e) =>
                    (location.hash = projectPath(e.target.value))
                  }
                >
                  {me.projects.map((p) => (
                    <option value={p.id} key={p.id}>
                      {p.name}
                    </option>
                  ))}
                </select>
              </>
            )}
          </div>
        )}
        <nav>
          {project && (
            <a href="#/">
              <ArrowLeft />
              全部项目
            </a>
          )}
          {joined && (
            <>
              <a
                className={!settings && page !== 'review' ? 'active' : ''}
                href={base}
              >
                <Library />
                知识库
              </a>
              <a
                className={page === 'review' ? 'active' : ''}
                href={base + '/review'}
              >
                <BookCheck />
                待确认
              </a>
              {maintainer && (
                <a
                  className={page === 'members' ? 'active' : ''}
                  href={base + '/members'}
                >
                  <Users />
                  项目成员
                </a>
              )}
              {maintainer && (
                <a
                  className={page === 'audit' ? 'active' : ''}
                  href={base + '/audit'}
                >
                  <ScrollText />
                  审计日志
                </a>
              )}
              <a
                className={page === 'tokens' ? 'active' : ''}
                href={base + '/tokens'}
              >
                <KeyRound />
                访问令牌
              </a>
            </>
          )}
          {!project && (
            <a className="active" href="#/">
              <Library />
              全部项目
            </a>
          )}
          {me.admin && !project && (
            <button onClick={() => setCreate('chat')}>
              <Settings2 />
              模型设置
            </button>
          )}
          {me.admin && !project && (
            <button onClick={() => setCreate('accounts')}>
              <UsersRound />
              账号管理
            </button>
          )}
          {me.admin && (
            <button onClick={() => setCreate('user')}>
              <UserPlus />
              创建用户
            </button>
          )}
        </nav>
        <div className="account">
          <b>{Array.from(me.username)[0]}</b>
          <div>
            {me.username}
            <small>{me.admin ? '系统管理员' : '团队账号'}</small>
          </div>
          <button
            className="ghost"
            title="退出登录"
            aria-label="退出登录"
            onClick={logout}
          >
            <LogOut />
          </button>
        </div>
      </aside>
      <main className="content">
        {!project ? (
          <section>
            <header>
              <h1>全部项目</h1>
              {me.admin && (
                <button
                  className="primary"
                  onClick={() => setCreate('project')}
                >
                  <Plus />
                  新建项目
                </button>
              )}
            </header>
            {pid && (
              <ErrorText message="没有找到项目，或你尚未获得访问权限。" />
            )}
            {me.projects.length ? (
              <div className="projects">
                {me.projects.map((p) => (
                  <a key={p.id} href={'#' + projectPath(p.id)}>
                    <FolderOpen />
                    <h2>{p.name}</h2>
                    <div className="bar">
                      {roles[p.role]}
                      <ArrowRight />
                    </div>
                  </a>
                ))}
              </div>
            ) : (
              <div className="empty">
                <LayersArt />
                <h2>{me.admin ? '创建第一个项目' : '还没有可访问的项目'}</h2>
                <p>
                  {me.admin
                    ? '为每个项目单独管理原话、规则和成员。'
                    : '请联系项目维护者添加你的账号。'}
                </p>
              </div>
            )}
          </section>
        ) : !joined ? (
          <section>
            <h1>{project.name}</h1>
            <p>加入项目后，方可查看内容。此操作会留下审计记录。</p>
            <button
              className="primary"
              disabled={action.busy}
              onClick={() =>
                action.run(async () => {
                  await api(projectPath(project.id) + '/members', {
                    username: me.username,
                    role: 'maintainer',
                  })
                  await refresh()
                })
              }
            >
              以维护者身份加入
            </button>
            <ErrorText message={action.error} />
          </section>
        ) : (
          <>
            <div className="crumb">
              {project.name} <span>{roles[project.role]}</span>
              <CopyText text={project.id} label="复制项目 ID" />
            </div>
            {maintainer && page === 'audit' ? (
              <section key={hash}>
                <header>
                  <h1>审计日志</h1>
                </header>
                <Audit base={projectPath(project.id)} />
              </section>
            ) : settings ? (
              <Settings
                key={hash}
                project={project}
                members={page === 'members'}
                me={me}
                refresh={refresh}
              />
            ) : (
              <Knowledge
                key={hash}
                project={project}
                review={page === 'review'}
                sourceId={page === 'records' ? id : undefined}
              />
            )}
          </>
        )}
      </main>
      {create === 'accounts' && me.admin && (
        <Accounts username={me.username} close={() => setCreate('')} />
      )}
      {create === 'chat' && me.admin && (
        <ChatSettings projects={me.projects} close={() => setCreate('')} />
      )}
      {(create === 'user' || create === 'project') && (
        <Create
          project={create === 'project'}
          close={() => setCreate('')}
          refresh={refresh}
        />
      )}
    </div>
  )
}

export default function App() {
  const [me, setMe] = useState<User>()
  const [setup, setSetup] = useState<boolean>()
  const [error, setError] = useState('')
  async function refresh(id?: string) {
    const user = await api<User>('/me')
    if (id) location.hash = projectPath(id)
    setMe(user)
  }
  async function load() {
    setError('')
    try {
      if (sessionStorage.getItem('session')) await refresh()
      else
        setSetup(!(await api<{ initialized: boolean }>('/status')).initialized)
    } catch (e) {
      setError((e as Error).message)
    }
  }
  function clear() {
    sessionStorage.removeItem('session')
    setMe(undefined)
    setSetup(false)
  }
  useEffect(() => {
    addEventListener('expired', clear)
    load()
    return () => removeEventListener('expired', clear)
  }, [])
  if (me)
    return (
      <Workspace
        me={me}
        refresh={refresh}
        logout={() => {
          api('/logout', {}).catch(() =>
            window.alert('已退出本机，未能确认服务端会话已失效。'),
          )
          clear()
          location.hash = '/'
        }}
      />
    )
  if (setup !== undefined)
    return (
      <>
        <Login setup={setup} done={load} />
        {error && <ErrorText message={error} />}
      </>
    )
  return (
    <div className="empty">
      <Brand />
      <Loading error={error} />
      {error && <button onClick={load}>重试</button>}
    </div>
  )
}
