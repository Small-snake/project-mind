import { useState } from 'react'
import { api, useGet, useAction } from './api'
import { Loading, Modal, ErrorText } from './ui'

interface Account {
  id: string
  username: string
  admin: boolean
  disabled: boolean
}
interface Entry {
  actor: string
  event: Record<string, unknown>
  created_at: string
}

const actions: Record<string, string> = {
  create_project: '创建项目',
  create_user: '创建账号',
  disable: '禁用账号',
  enable: '启用账号',
  reset: '重置密码',
  record: '记录原话',
  import: '批量导入',
  classify: '修改分类',
  approve: '批准变更',
  reject: '驳回提议',
  split: '拆分规则',
}
function describe(e: Entry['event']) {
  if (e.member)
    return (
      '调整项目成员 · ' +
      e.member +
      ' · ' +
      (
        {
          maintainer: '维护者',
          contributor: '贡献者',
          reader: '读者',
          none: '移除',
        } as Record<string, string>
      )[String(e.role)]
    )
  if (e.issued) return e.write ? '签发可追加令牌' : '签发只读令牌'
  if (e.revoked) return '撤销令牌'
  if (e.state) return e.state === 'active' ? '发布规则' : '提交规则'
  return actions[String(e.action ?? e.decision)] ?? '项目操作'
}

export function Audit({ base = '' }: { base?: string }) {
  const [offset, move] = useState(0)
  const [actor, filter] = useState('')
  const [rev, refresh] = useState(0)
  const { data, error } = useGet<{ entries: Entry[]; more: boolean }>(
    base +
      '/audit?offset=' +
      offset +
      (actor ? '&actor=' + encodeURIComponent(actor) : ''),
    rev,
  )
  return (
    <>
      <form
        className="row audit-filters"
        onSubmit={(e) => {
          e.preventDefault()
          filter(String(new FormData(e.currentTarget).get('actor')).trim())
          move(0)
          refresh((n) => n + 1)
        }}
      >
        <input
          name="actor"
          type="search"
          aria-label="操作人"
          placeholder="按完整用户名筛选"
        />
        <button>查询</button>
        <button
          type="reset"
          onClick={() => {
            filter('')
            move(0)
            refresh((n) => n + 1)
          }}
        >
          重置
        </button>
      </form>
      {!data ? (
        <Loading error={error} />
      ) : (
        <>
          {!data.entries.length && <p>没有匹配的操作记录。</p>}
          {data.entries.map(({ actor, event, created_at }, i) => (
            <article key={i} className="audit-row">
              <div className="row">
                <strong>{describe(event)}</strong>
                <span>{String(event.username ?? event.target ?? '')}</span>
                {event.action === 'import' && (
                  <span>{String(event.documents)} 份文档</span>
                )}
                {event.action === 'classify' && (
                  <span>{String(event.category || '未分类')}</span>
                )}
              </div>
              <small>
                {actor} · {new Date(created_at).toLocaleString()}
              </small>
              {base && typeof event.record === 'string' && (
                <a
                  className="link"
                  href={'#' + base + '/records/' + event.record}
                >
                  查看原文
                </a>
              )}
              {Array.isArray(event.records) && (
                <details>
                  <summary>查看 {event.records.length} 条原文</summary>
                  {event.records.map((id, i) => (
                    <a
                      className="link"
                      key={id}
                      href={'#' + base + '/records/' + id}
                    >
                      记录 {i + 1}
                    </a>
                  ))}
                </details>
              )}
              {event.version || event.revoked || event.issued ? (
                <small>
                  {' '}
                  · ID {String(event.version ?? event.revoked ?? event.issued)}
                </small>
              ) : null}
            </article>
          ))}
          {(data.more || offset > 0) && (
            <div className="row">
              <button disabled={!offset} onClick={() => move(offset - 50)}>
                上一页
              </button>
              <span>第 {offset / 50 + 1} 页</span>
              <button disabled={!data.more} onClick={() => move(offset + 50)}>
                下一页
              </button>
            </div>
          )}
        </>
      )}
    </>
  )
}

export function Accounts({
  close,
  username,
}: {
  close: () => void
  username: string
}) {
  const [rev, refresh] = useState(0)
  const { data, error } = useGet<Account[]>('/users', rev)
  const [audit, setAudit] = useState(false)
  const [edit, change] = useState<{
    account: Account
    action: 'reset' | 'disable' | 'enable'
  }>()
  const [message, notify] = useState('')
  const { busy, run, error: failure } = useAction()
  const [query, search] = useState('')
  return (
    <Modal close={close} title="账号管理" busy={busy}>
      {edit ? (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            const { account, action } = edit
            const password =
              new FormData(e.currentTarget).get('password') ?? undefined
            run(async () => {
              await api('/users/' + account.id, { action, password })
              if (account.username === username) {
                window.dispatchEvent(new Event('expired'))
                return
              }
              notify(account.username + ' · ' + actions[action] + '成功')
              change(undefined)
              refresh((n) => n + 1)
            })
          }}
        >
          <h3>
            {actions[edit.action]} · {edit.account.username}
          </h3>
          <p>
            {edit.action === 'enable'
              ? '重新启用后可用原密码登录，旧令牌仍然失效。'
              : '将立即撤销此账号的全部会话和项目令牌，保留历史记录及项目角色。'}
          </p>
          {edit.action === 'reset' && (
            <label>
              新密码
              <input
                required
                type="password"
                name="password"
                autoComplete="new-password"
                minLength={8}
                placeholder="至少 8 个字符"
              />
            </label>
          )}
          <ErrorText message={failure} />
          <div className="row">
            <button disabled={busy} className="primary">
              {edit.action === 'reset'
                ? '确认重置'
                : edit.action === 'disable'
                  ? '确认禁用'
                  : '确认启用'}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => change(undefined)}
            >
              取消
            </button>
          </div>
        </form>
      ) : (
        <>
          <div className="tabs">
            <button aria-pressed={!audit} onClick={() => setAudit(false)}>
              用户列表
            </button>
            <button aria-pressed={audit} onClick={() => setAudit(true)}>
              账号审计
            </button>
          </div>
          {audit ? (
            <Audit />
          ) : !data ? (
            <Loading error={error} />
          ) : (
            <>
              <input
                aria-label="查找用户"
                type="search"
                placeholder="查找用户名"
                value={query}
                onChange={(e) => search(e.target.value)}
              />
              {message && (
                <p className="success" role="status">
                  {message}
                </p>
              )}
              {data
                .filter((u) => u.username.includes(query.trim()))
                .map((account) => (
                  <div className="account-line bar" key={account.id}>
                    <div>
                      <strong>{account.username}</strong>{' '}
                      <small>
                        {account.admin ? '管理员' : '团队账号'} ·{' '}
                        {account.disabled ? '已禁用' : '正常'}
                      </small>
                    </div>
                    <div className="row">
                      <button
                        className="link"
                        onClick={() => change({ account, action: 'reset' })}
                      >
                        {account.username === username
                          ? '修改我的密码'
                          : '重置密码'}
                      </button>
                      {account.username !== username && (
                        <button
                          onClick={() =>
                            change({
                              account,
                              action: account.disabled ? 'enable' : 'disable',
                            })
                          }
                        >
                          {account.disabled ? '启用' : '禁用'}
                        </button>
                      )}
                    </div>
                  </div>
                ))}
            </>
          )}
        </>
      )}
    </Modal>
  )
}
