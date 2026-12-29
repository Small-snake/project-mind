import { afterEach, expect, test, vi } from 'vitest'
import {
  render,
  screen,
  cleanup,
  waitFor,
  fireEvent,
} from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import App from './App'
import type { Results } from './api'

const projects = [
  { id: 'a', name: '商城', role: 'maintainer' },
  { id: 'b', name: '库存', role: 'reader' },
]
function server(
  initialized = true,
  search?: (params: Record<string, string>) => Partial<Results>,
) {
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
    if (url.pathname === '/api/settings/chat/models')
      return respond({ models: ['alpha', 'beta'] })
    if (url.pathname === '/api/settings/chat')
      return respond({
        base_url: 'https://ai.company.test/v1',
        model: 'team',
        has_key: true,
        projects: ['a'],
        managed: false,
      })
    if (url.pathname === '/api/users')
      return respond([
        { id: 'u', username: 'bob', admin: false, disabled: false },
      ])
    if (url.pathname === '/api/users/u') return respond({ ok: true })
    if (url.pathname.endsWith('/audit'))
      return respond({
        entries: [
          {
            actor: 'alice',
            event: { action: 'create_project' },
            created_at: '2026-12-02T00:00:00Z',
          },
        ],
        more: false,
      })
    if (url.pathname.endsWith('/chat/test'))
      return respond({ ok: true, elapsed_ms: 21 })
    if (url.pathname.endsWith('/categories')) return respond(['产品'])
    if (url.pathname.endsWith('/conflicts'))
      return respond([{ state: 'active', body: '7天' }])
    if (url.pathname.endsWith('/import'))
      return respond({ documents: 2, records: ['1', '2'] })
    const record = {
      id: 'r1',
      author: 'alice',
      source: '手动记录',
      created_at: '2026-12-02T00:00:00Z',
      text: '原始内容',
    }
    if (url.pathname === '/api/projects/a/ask')
      return respond({ answer: '只支持全额退款。', evidence: [record] })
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
        search_mode: 'keyword',
        semantic_status: 'disabled',
        ...search?.(Object.fromEntries(url.searchParams)),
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
  expect((screen.getByLabelText('密码') as HTMLInputElement).minLength).toBe(8)
  await user.type(screen.getByLabelText('密码'), '12345678')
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
  expect(screen.queryByRole('group', { name: '搜索方式' })).toBeNull()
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
  expect(JSON.parse(String(decision?.[1]?.body))).toEqual({
    action: 'approve',
    expected_active_id: 'v1',
  })
})

test('未启用语义搜索时仅开放关键词搜索', async () => {
  server()
  history.replaceState({}, '', '/#/projects/a')
  render(<App />)
  await screen.findByText(/本项目未启用语义搜索/)
  expect(screen.getByText('关键词').getAttribute('aria-pressed')).toBe('true')
  for (const mode of ['混合', '语义'])
    expect(screen.getByText(mode).hasAttribute('disabled')).toBe(true)
})

test('混合搜索沿用项目默认设置，输入法选词和空查询切换模式不重复请求', async () => {
  const search = vi.fn(() => ({
    search_mode: 'hybrid' as const,
    semantic_status: 'ready' as const,
  }))
  server(true, search)
  const user = userEvent.setup()
  history.replaceState({}, '', '/#/projects/a')
  render(<App />)
  await screen.findByText(/同时匹配关键词/)
  expect(screen.getByText('混合').getAttribute('aria-pressed')).toBe('true')
  const input = screen.getByLabelText('搜索知识库')
  fireEvent.compositionStart(input)
  await user.type(input, 'tui')
  await new Promise((resolve) => setTimeout(resolve, 350))
  expect(search).toHaveBeenCalledTimes(1)
  fireEvent.change(input, { target: { value: '退款' } })
  fireEvent.compositionEnd(input)
  await waitFor(() => expect(search).toHaveBeenCalledTimes(2))
  expect(search).toHaveBeenLastCalledWith({ q: '退款' })
  await user.clear(input)
  await waitFor(() => expect(search).toHaveBeenCalledTimes(3))
  await user.click(screen.getByText('语义'))
  expect(search).toHaveBeenCalledTimes(3)
})

test('搜索方式随翻页保留，切换后回到首页，区分索引未完成与关键词回退', async () => {
  const search = vi.fn(({ mode }: Record<string, string>): Partial<Results> => {
    if (mode === 'semantic')
      return { semantic_status: 'unavailable', search_mode: 'keyword' }
    if (mode === 'keyword')
      return { semantic_status: 'ready', search_mode: 'keyword' }
    return { semantic_status: 'indexing', search_mode: 'hybrid', more: true }
  })
  server(true, search)
  const user = userEvent.setup()
  history.replaceState({}, '', '/#/projects/a')
  render(<App />)
  await screen.findByText(/语义结果可能不完整/)
  await user.click(screen.getByText('关键词'))
  await user.type(screen.getByLabelText('搜索知识库'), '退款')
  await waitFor(() => expect(search).toHaveBeenCalledTimes(2))
  expect(search).toHaveBeenLastCalledWith({ q: '退款', mode: 'keyword' })
  await user.click(screen.getByText('混合'))
  await user.click(await screen.findByText('下一页'))
  expect(search).toHaveBeenLastCalledWith({
    q: '退款',
    mode: 'hybrid',
    offset: '50',
  })
  await user.click(screen.getByText('语义'))
  await screen.findByText(/语义搜索暂不可用。本次已改用关键词搜索/)
  expect(search).toHaveBeenLastCalledWith({ q: '退款', mode: 'semantic' })
  expect(screen.getByText('语义').getAttribute('aria-pressed')).toBe('true')
  expect(screen.getByText('原始内容')).toBeTruthy()
})

test('用户主动提问后才请求 AI，并展示可追溯的原始记录', async () => {
  const requests = server(true, () => ({
    chat_enabled: true,
    search_mode: 'keyword',
  }))
  const user = userEvent.setup()
  history.replaceState({}, '', '/#/projects/a')
  render(<App />)
  await user.click(await screen.findByRole('button', { name: 'AI 问答' }))
  await user.type(screen.getByLabelText('向当前项目提问'), '如何退款')
  expect(requests.mock.calls.some(([url]) => url.endsWith('/ask'))).toBe(false)
  await user.click(screen.getByRole('button', { name: '提问' }))
  await screen.findByText('只支持全额退款。')
  expect(screen.getAllByText('原始内容')).toHaveLength(2)
  expect(screen.getAllByText('查看原文').at(-1)?.getAttribute('href')).toBe(
    '#/projects/a/records/r1',
  )
  const post = requests.mock.calls.find(([url]) => url.endsWith('/ask'))
  expect(JSON.parse(String(post?.[1]?.body))).toEqual({ question: '如何退款' })
})

test('管理员通过项目名称变更问答范围，保留已设置密钥', async () => {
  const requests = server()
  const user = userEvent.setup()
  render(<App />)
  await user.click(await screen.findByRole('button', { name: '模型设置' }))
  const first = await screen.findByRole('checkbox', { name: '商城' })
  expect((first as HTMLInputElement).checked).toBe(true)
  await user.click(first)
  await user.click(screen.getByRole('checkbox', { name: '库存' }))
  await user.click(screen.getByRole('button', { name: '保存设置' }))
  await screen.findByText(/设置已保存/)
  const saved = requests.mock.calls.find(
    ([url, opts]) => url === '/api/settings/chat' && opts?.method === 'POST',
  )
  expect(JSON.parse(String(saved?.[1]?.body))).toEqual({
    base_url: 'https://ai.company.test/v1',
    model: 'team',
    projects: ['b'],
  })
})

test('从接口查询并选择模型，换地址后不沿用旧选择', async () => {
  const requests = server()
  const user = userEvent.setup()
  render(<App />)
  await user.click(await screen.findByRole('button', { name: '模型设置' }))
  await user.click(await screen.findByRole('button', { name: '获取模型' }))
  await screen.findByRole('option', { name: 'beta' })
  const query = requests.mock.calls.find(([url]) => url.endsWith('/models'))
  expect(JSON.parse(String(query?.[1]?.body))).toEqual({
    base_url: 'https://ai.company.test/v1',
  })
  const select = screen.getByRole('combobox', {
    name: '问答模型',
  }) as HTMLSelectElement
  await user.selectOptions(select, 'beta')
  const base = screen.getByLabelText('OpenAI 兼容接口地址')
  await user.clear(base)
  await user.type(base, 'https://new.example/v1')
  expect(select.value).toBe('')
  expect(screen.queryByRole('option', { name: 'beta' })).toBeNull()
  await user.type(screen.getByLabelText('API Key（可选）'), 'newkey')
  await user.click(screen.getByRole('button', { name: '获取模型' }))
  await screen.findByRole('option', { name: 'alpha' })
  await user.selectOptions(select, 'alpha')
  await user.click(screen.getByRole('button', { name: '保存设置' }))
  await screen.findByText(/设置已保存/)
  const saved = requests.mock.calls.find(
    ([url, opts]) => url === '/api/settings/chat' && opts?.method === 'POST',
  )
  expect(JSON.parse(String(saved?.[1]?.body))).toEqual({
    base_url: 'https://new.example/v1',
    model: 'alpha',
    key: 'newkey',
    projects: ['a'],
  })
})

test('获取列表失败时保留原有模型和会话，可以重试', async () => {
  const requests = server()
  const user = userEvent.setup()
  render(<App />)
  await user.click(await screen.findByRole('button', { name: '模型设置' }))
  const get = await screen.findByRole('button', { name: '获取模型' })
  requests.mockResolvedValueOnce(
    new Response(JSON.stringify({ error: '模型服务拒绝访问' }), {
      status: 502,
    }),
  )
  await user.click(get)
  await screen.findByText('模型服务拒绝访问')
  expect(
    (screen.getByRole('combobox', { name: '问答模型' }) as HTMLSelectElement)
      .value,
  ).toBe('team')
  expect(sessionStorage.getItem('session')).toBe('session')
  await user.click(get)
  await screen.findByRole('option', { name: 'beta' })
  expect(screen.queryByText('模型服务拒绝访问')).toBeNull()
})

test('审批时生效版本变更，重新加载对比且不自动批准', async () => {
  const requests = server()
  const user = userEvent.setup()
  history.replaceState({}, '', '/#/projects/a/review')
  render(<App />)
  await user.click(await screen.findByText('核对变更'))
  await screen.findByText('7天')
  requests.mockResolvedValueOnce(
    new Response(JSON.stringify({ error: '生效版本已变化，请重新核对' }), {
      status: 409,
    }),
  )
  await user.click(screen.getByText('确认替代当前版本'))
  await screen.findByText(/生效版本已变化/)
  await waitFor(() =>
    expect(
      requests.mock.calls.filter(([url]) => url.includes('/versions?')),
    ).toHaveLength(2),
  )
  expect(
    requests.mock.calls.filter(([url]) => url.endsWith('/decision')),
  ).toHaveLength(1)
})

test('长原话节选按字符定位并保留完整原文入口', async () => {
  const requests = server(true, () => ({ chat_enabled: true }))
  const user = userEvent.setup()
  history.replaceState({}, '', '/#/projects/a')
  render(<App />)
  await user.click(await screen.findByRole('button', { name: 'AI 问答' }))
  await user.type(screen.getByLabelText('向当前项目提问'), '退款')
  requests.mockResolvedValueOnce(
    new Response(
      JSON.stringify({
        answer: '请核对',
        evidence: [
          {
            id: 'original',
            text: '🧾开头退款七天。结尾',
            author: 'PM',
            source: '评审',
            created_at: '2026-12-02T00:00:00Z',
            excerpt_start: 3,
            excerpt_end: 8,
          },
        ],
      }),
    ),
  )
  await user.click(screen.getByRole('button', { name: '提问' }))
  await screen.findByText('退款七天。')
  expect(screen.getAllByText('查看原文').at(-1)?.getAttribute('href')).toBe(
    '#/projects/a/records/original',
  )
})

test('管理员可测试当前选择的模型，不必保存或授权项目', async () => {
  const requests = server()
  const user = userEvent.setup()
  render(<App />)
  await user.click(await screen.findByText('模型设置'))
  await user.click(await screen.findByText('获取模型'))
  await user.selectOptions(await screen.findByLabelText('问答模型'), 'beta')
  await user.click(screen.getByText('测试连接'))
  await screen.findByText(/连接成功/)
  const sent = requests.mock.calls.find(([url]) => url.endsWith('/chat/test'))
  expect(JSON.parse(String(sent?.[1]?.body))).toEqual({
    base_url: 'https://ai.company.test/v1',
    model: 'beta',
  })
})
test('项目支持分类筛选、预览多文件并一次提交', async () => {
  const requests = server()
  const user = userEvent.setup()
  render(<App />)
  await user.click(await screen.findByText('商城'))
  await user.selectOptions(await screen.findByLabelText('知识分类'), '产品')
  await waitFor(() =>
    expect(
      requests.mock.calls.some(([url]) =>
        url.includes('category=' + encodeURIComponent('产品')),
      ),
    ).toBe(true),
  )
  await user.click(screen.getByText('批量导入'))
  const files = ['a.md', 'b.markdown'].map(
    (name) => new File(['  # 原话🧾\r\n'], name),
  )
  await user.upload(screen.getByLabelText('选择文档'), files)
  await screen.findByText('a.md')
  expect(requests.mock.calls.some(([url]) => url.endsWith('/import'))).toBe(
    false,
  )
  await user.click(screen.getByText('确认导入'))
  await waitFor(() =>
    expect(requests.mock.calls.some(([url]) => url.endsWith('/import'))).toBe(
      true,
    ),
  )
  const sent = requests.mock.calls.find(([url]) => url.endsWith('/import'))
  expect(
    JSON.parse(String(sent?.[1]?.body)).documents.map(
      (d: { text: string }) => d.text,
    ),
  ).toEqual(['  # 原话🧾\r\n', '  # 原话🧾\r\n'])
})
test('管理员可重置账号，维护者能查看本项目审计', async () => {
  const requests = server()
  const user = userEvent.setup()
  render(<App />)
  await user.click(await screen.findByText('账号管理'))
  await user.click(await screen.findByText('重置密码'))
  await user.type(screen.getByLabelText('新密码'), '12345678')
  await user.click(screen.getByText('确认重置'))
  await waitFor(() =>
    expect(requests.mock.calls.some(([url]) => url === '/api/users/u')).toBe(
      true,
    ),
  )
  await user.click(screen.getByLabelText('关闭'))
  await user.click(screen.getByText('商城'))
  await user.click(await screen.findByText('审计日志'))
  await screen.findByText('创建项目')
})
test('编辑同名规则提示内容差异，禁止直接发布', async () => {
  server()
  const user = userEvent.setup()
  render(<App />)
  await user.click(await screen.findByText('商城'))
  await user.click(await screen.findByText('新建规则'))
  await user.type(screen.getByLabelText('规则标题'), '期限')
  await user.type(screen.getByLabelText('规则内容'), '15天')
  await screen.findByText(/可能冲突/)
  expect((screen.getByLabelText(/立即发布/) as HTMLInputElement).disabled).toBe(
    true,
  )
})
