import { useState } from 'react'
import { KeyRound, Plus, UserPlus } from 'lucide-react'
import {
  api,
  projectPath,
  roles,
  useAction,
  useGet,
  type User,
  type Project,
  type Role,
} from './api'
import { CopyText, ErrorText, Loading, Modal } from './ui'

interface Member {
  username: string
  role: Role
}
interface Token {
  id: string
  name: string
  write: boolean
}
interface Props {
  members: boolean
  project: Project
  me: User
  refresh: () => Promise<void>
}

export function Settings({ members, project, me, refresh }: Props) {
  const path = projectPath(project.id) + (members ? '/members' : '/tokens')
  const [revision, setRevision] = useState(0)
  const { data, error } = useGet<(Member | Token)[]>(path, revision)
  const [adding, add] = useState(false)
  const [token, setToken] = useState('')
  const [username, setUsername] = useState('')
  const [role, setRole] = useState<Role>('reader')
  const action = useAction()
  const title = members ? '项目成员' : '访问令牌'
  function update() {
    setRevision((r) => r + 1)
    add(false)
    setUsername('')
    setRole('reader')
  }
  return (
    <section>
      <header>
        <h1>{title}</h1>
        <button className="primary" onClick={() => add(true)}>
          {members ? (
            <>
              <UserPlus />
              添加成员
            </>
          ) : (
            <>
              <Plus />
              创建令牌
            </>
          )}
        </button>
      </header>
      <p>
        {members
          ? '读者可以查阅项目内容，贡献者可以记录和提出规则，维护者还可审核变更和管理成员。'
          : '仅显示你在本项目创建的令牌。撤销后，使用该令牌的客户端会失去访问权限。'}
      </p>
      {!adding && <ErrorText message={action.error} />}
      {!data ? (
        <Loading error={error} />
      ) : !data.length ? (
        <div className="empty">
          <KeyRound />
          <h2>暂无访问令牌</h2>
          <p>为 CLI 或 MCP 客户端创建专用令牌。</p>
        </div>
      ) : (
        data.map((item) =>
          'username' in item ? (
            <article className="bar" key={item.username}>
              <strong>
                {item.username}
                {item.username === me.username ? '（我）' : ''}
              </strong>
              <select
                aria-label={item.username + ' 的角色'}
                value={item.role}
                disabled={action.busy}
                onChange={(e) => {
                  const next = e.target.value
                  if (
                    next === 'none' &&
                    !confirm('确认移除成员 ' + item.username + '？')
                  )
                    return
                  if (
                    me.username === item.username &&
                    next !== 'none' &&
                    !confirm('更改角色后将失去项目管理权限，确认继续？')
                  )
                    return
                  action.run(async () => {
                    await api(path, { username: item.username, role: next })
                    if (me.username === item.username) await refresh()
                    update()
                  })
                }}
              >
                {Object.entries(roles).map(([key, name]) => (
                  <option key={key} value={key}>
                    {key === 'none' ? '移除成员' : name}
                  </option>
                ))}
              </select>
            </article>
          ) : (
            <article className="bar" key={item.id}>
              <div>
                <strong>{item.name}</strong>
                <small>
                  {item.write ? '读取与追加原话' : '只读'} · {item.id}
                </small>
              </div>
              <button
                className="danger"
                disabled={action.busy}
                onClick={() => {
                  if (confirm('确认撤销令牌「' + item.name + '」？'))
                    action.run(async () => {
                      await api(path + '/' + item.id, undefined, 'DELETE')
                      update()
                    })
                }}
              >
                撤销
              </button>
            </article>
          ),
        )
      )}
      {adding && (
        <Modal
          title={members ? '添加成员' : '创建令牌'}
          close={update}
          busy={action.busy}
        >
          <form
            onSubmit={(e) => {
              e.preventDefault()
              const form = new FormData(e.currentTarget)
              action.run(async () => {
                if (members) {
                  if (
                    data?.some(
                      (row) =>
                        'username' in row && row.username === username.trim(),
                    )
                  )
                    throw Error('已是项目成员，请从列表修改角色。')
                  await api(path, { username: username.trim(), role })
                } else
                  setToken(
                    (
                      await api<{ token: string }>(path, {
                        name: form.get('name'),
                        write: form.has('write'),
                      })
                    ).token,
                  )
                update()
              })
            }}
          >
            {members ? (
              <>
                <label>
                  已有账号的用户名
                  <input
                    value={username}
                    onChange={(e) => setUsername(e.target.value)}
                    required
                  />
                </label>
                <label>
                  项目角色
                  <select
                    value={role}
                    onChange={(e) => setRole(e.target.value as Role)}
                  >
                    <option value="reader">读者</option>
                    <option value="contributor">贡献者</option>
                    <option value="maintainer">维护者</option>
                  </select>
                </label>
              </>
            ) : (
              <>
                <label>
                  令牌名称
                  <input name="name" placeholder="例如，开发机 CLI" required />
                </label>
                {project.role !== 'reader' && (
                  <label className="check">
                    <input type="checkbox" name="write" />
                    允许追加原话
                  </label>
                )}
                <small>默认只读，权限受你的项目角色限制。</small>
              </>
            )}
            <ErrorText message={action.error} />
            <button disabled={action.busy || !data} className="primary">
              确认
            </button>
          </form>
        </Modal>
      )}
      {token && (
        <Modal title="请保存令牌" close={() => setToken('')}>
          <p>令牌只显示一次，请妥善保管。</p>
          <code>{token}</code>
          <CopyText text={token} label="复制令牌" />
        </Modal>
      )}
    </section>
  )
}
