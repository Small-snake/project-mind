import { afterEach, expect, test, vi } from 'vitest'
import { render, screen, cleanup, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import App from './App'

const projects = [
  { id: 'a', name: '商城', role: 'maintainer' },
  { id: 'b', name: '库存', role: 'reader' },
]
function server(initialized = true) {
  vi.stubGlobal('scrollTo', vi.fn())
  HTMLDialogElement.prototype.showModal = function () {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function () {
    this.open = false
  }
  const requests = vi.fn(async (input: string, options: RequestInit = {}) => {
    const url = new URL(input, location.origin)
    const respond = (data: unknown) => new Response(JSON.stringify(data))
    if (url.pathname === '/api/status') return respond({ initialized })
    if (url.pathname === '/api/setup') return respond({ token: 'session' })
    if (new Headers(options.headers).get('Authorization') !== 'Bearer session')
      return new Response('{}', { status: 401 })
    if (url.pathname === '/api/me')
      return respond({ username: 'alice', admin: true, projects })
    const record = {
      id: 'r1',
      author: 'alice',
      source: '手动记录',
      created_at: '2026-12-02T00:00:00Z',
      text: '原始内容',
    }
    if (url.pathname === '/api/projects/a/records')
      return respond({ ...record, ...JSON.parse(String(options.body)) })
    const rule = {
      id: 'v2',
      title: '期限',
      author: 'alice',
      created_at: record.created_at,
      state: 'pending',
      body: '15天',
      evidence: [record],
    }
    if (url.pathname.endsWith('/versions'))
      return respond([
        rule,
        { ...rule, id: 'v1', state: 'active', body: '7天' },
      ])
    if (url.pathname.endsWith('/decision')) return respond({})
    if (
      url.pathname.endsWith('/search') &&
      url.searchParams.get('state') === 'pending'
    )
      return respond({
        versions: [rule],
        records: [],
        more: !url.searchParams.has('offset'),
      })
    if (url.pathname.endsWith('/search'))
      return respond({
        records: url.pathname.includes('/a/') ? [record] : [],
        versions: [],
      })
    return new Response('{"error":"unknown"}', { status: 404 })
  })
  vi.stubGlobal('fetch', requests)
  if (initialized) sessionStorage.setItem('session', 'session')
  return requests
}
afterEach(() => {
  cleanup()
  history.replaceState({}, '', '/')
  sessionStorage.clear()
  vi.unstubAllGlobals()
})

test('首次设置后进入项目选择页，凭据只保留在本标签页', async () => {
  const requests = server(false)
  const user = userEvent.setup()
  render(<App />)
  await user.type(await screen.findByLabelText('初始化密钥'), 'key')
  await user.type(screen.getByLabelText('用户名'), 'alice')
  await user.type(screen.getByLabelText('密码'), 'a strong password')
  await user.click(screen.getByRole('button', { name: '创建管理员' }))
  await screen.findByText('商城')
  expect(sessionStorage.getItem('session')).toBe('session')
  expect(requests.mock.calls.some(([url]) => url.includes('/projects/'))).toBe(
    false,
  )
})
test('项目切换后隐藏原有内容，读者无法写入', async () => {
  server()
  const user = userEvent.setup()
  render(<App />)
  await user.click(await screen.findByText('商城'))
  await screen.findByText('原始内容')
  await user.selectOptions(screen.getByLabelText('切换项目'), 'b')
  await waitFor(() => expect(screen.queryByText('原始内容')).toBeNull())
  expect(screen.queryByRole('button', { name: '记录原话' })).toBeNull()
})
test('保存原话时保留空格、换行、标点和表情', async () => {
  const requests = server()
  const user = userEvent.setup()
  render(<App />)
  await user.click(await screen.findByText('商城'))
  await user.click(await screen.findByRole('button', { name: '记录原话' }))
  const text = '  “7 天”  \n🤝  '
  await user.click(screen.getByLabelText('原文'))
  await user.paste(text)
  await user.click(screen.getByRole('button', { name: '保存原话' }))
  const post = requests.mock.calls.find(([url]) =>
    url.endsWith('/projects/a/records'),
  )
  expect(JSON.parse(String(post?.[1]?.body)).text).toBe(text)
})

test('待确认按页查询，比较历史和证据后仅批准目标版本', async () => {
  const requests = server()
  const user = userEvent.setup()
  history.replaceState({}, '', '/#/projects/a/review')
  render(<App />)
  await user.click(await screen.findByText('下一页'))
  await user.click(await screen.findByText('核对变更'))
  await screen.findByText('7天')
  expect(screen.getAllByText('15天')).toHaveLength(2)
  expect(screen.getAllByText('原始内容')).toHaveLength(3)
  await user.click(screen.getByText('确认替代当前版本'))
  await screen.findByText('规则已生效')
  expect(
    requests.mock.calls.some(([url]) =>
      url.includes('state=pending&offset=50'),
    ),
  ).toBe(true)
  const decision = requests.mock.calls.find(([url]) =>
    url.endsWith('/a/versions/v2/decision'),
  )
  expect(JSON.parse(String(decision?.[1]?.body))).toEqual({ action: 'approve' })
})
