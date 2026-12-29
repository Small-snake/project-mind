import { Category, Import } from './Import'
import { useEffect, useState } from 'react'
import {
  BookOpen,
  FileUp,
  MessagesSquare,
  History,
  Plus,
  Search,
  Quote,
  GitPullRequest,
  ArrowUpRight,
  RefreshCw,
} from 'lucide-react'
import {
  api,
  ApiError,
  projectPath,
  useAction,
  useGet,
  type Project,
  type Source,
  type Version,
  type Results,
  type SearchMode,
} from './api'
import { CopyText, ErrorText, LayersArt, Loading, Modal } from './ui'

const states = {
  active: '已生效',
  pending: '待确认',
  superseded: '已替代',
  rejected: '已驳回',
}
function meta(item: Version | Source) {
  return (
    <small>
      {item.author} · {new Date(item.created_at).toLocaleString('zh-CN')}
    </small>
  )
}

function Evidence({ record, base }: { record: Source; base: string }) {
  const href = '#' + base + '/records/' + record.id
  const excerpt =
    record.excerpt_start !== undefined && record.excerpt_end !== undefined
      ? Array.from(record.text)
          .slice(record.excerpt_start, record.excerpt_end)
          .join('')
      : undefined
  return (
    <blockquote>
      <div className="row">
        <Quote />
        <strong>{record.source}</strong>
        {record.category && <span className="tag">{record.category}</span>}
        {meta(record)}
      </div>
      {excerpt && <small>原文节选 · 可打开原文查看完整上下文</small>}
      <div className="text">{excerpt ?? record.text}</div>
      <div className="row">
        <a href={href} className="link">
          查看原文
          <ArrowUpRight />
        </a>
        <CopyText
          label="复制链接"
          text={new URL(href, location.href).toString()}
        />
      </div>
    </blockquote>
  )
}
function Rule({
  item,
  base,
  children,
}: {
  item: Version
  base: string
  children?: React.ReactNode
}) {
  return (
    <article>
      <div className="row">
        <span className={'tag ' + item.state}>{states[item.state]}</span>
        <h3>{item.title}</h3>
        {item.conflict && (
          <span className="conflict">同名规则内容不同，请核对</span>
        )}
      </div>
      {meta(item)}
      <div className="text">{item.body}</div>
      {item.evidence.length ? (
        item.evidence.map((r) => <Evidence base={base} record={r} key={r.id} />)
      ) : (
        <ErrorText message="缺少原文依据，请勿采信。" />
      )}
      {children}
    </article>
  )
}

type Panel =
  | { type: 'import' }
  | { type: 'category'; record: Source }
  | { type: 'capture' }
  | { type: 'ask' }
  | { type: 'edit'; record?: Source; title?: string }
  | { type: 'history'; title: string; candidate?: Version }
type FormProps = {
  base: string
  close: () => void
  done: (message: string) => void
  maintainer: boolean
}

function Ask({
  base,
  close,
  initial,
}: Pick<FormProps, 'base' | 'close'> & { initial: string }) {
  const [question, setQuestion] = useState(initial)
  const [result, setResult] = useState<{
    answer: string
    evidence: Source[]
  }>()
  const { busy, error, run } = useAction()
  return (
    <Modal title="AI 问答" close={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          setResult(undefined)
          run(async () => {
            const data = await api<{ answer: string; evidence: Source[] }>(
              base + '/ask',
              { question: question.trim() },
            )
            if (!data.evidence?.length || !data.answer?.trim())
              throw Error('没有可核对的原文依据。')
            setResult(data)
          })
        }}
      >
        <label>
          向当前项目提问
          <textarea
            rows={3}
            required
            disabled={busy}
            value={question}
            placeholder="例如，用户注销账号后还能查到历史订单吗？"
            onChange={(e) => {
              setQuestion(e.target.value)
              setResult(undefined)
            }}
          />
        </label>
        <small>
          提问后，问题和当前项目的相关资料将发送给管理员配置的模型。
        </small>
        <button className="primary" disabled={busy || !question.trim()}>
          {busy ? '正在查找依据…' : '提问'}
        </button>
        <ErrorText message={error} />
      </form>
      {result && (
        <section aria-label="回答与原文">
          <h3 className="sub">AI 参考回答 · 请核对原话</h3>
          <div className="text">{result.answer}</div>
          {result.evidence.map((r) => (
            <Evidence key={r.id} record={r} base={base} />
          ))}
        </section>
      )}
    </Modal>
  )
}

function Classify({
  base,
  close,
  done,
  record,
  categories,
}: FormProps & { record: Source; categories: string[] }) {
  const action = useAction()
  return (
    <Modal title="修改分类" close={close} busy={action.busy}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          const category =
            String(
              new FormData(e.currentTarget).get('category') || '',
            ).trim() || null
          action.run(async () => {
            await api(base + '/records/' + record.id + '/category', {
              category,
            })
            done('分类已更新')
          })
        }}
      >
        <p>{record.source} · 留空即可移除分类，原文内容保持不变。</p>
        <Category categories={categories} initial={record.category || ''} />
        <ErrorText message={action.error} />
        <button disabled={action.busy} className="primary">
          保存分类
        </button>
      </form>
    </Modal>
  )
}

function Capture({
  categories,
  base,
  close,
  saved,
}: Pick<FormProps, 'base' | 'close'> & {
  categories: string[]
  saved: (r: Source) => void
}) {
  const { busy, run, error } = useAction()
  return (
    <Modal title="记录原话" close={close} busy={busy}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          const data = new FormData(e.currentTarget)
          const text = data.get('text')
          const source = String(data.get('source')).trim() || undefined
          run(async () =>
            saved(
              await api<Source>(base + '/records', {
                text,
                source,
                category: data.get('category') || undefined,
              }),
            ),
          )
        }}
      >
        <label>
          原文
          <textarea
            required
            name="text"
            rows={8}
            placeholder="粘贴对话或写下原话，保留原有换行和标点。"
          />
        </label>
        <label>
          来源（可选）
          <input name="source" placeholder="例如，需求评审会议" />
        </label>
        <Category categories={categories} />
        <small>原话保存后无法编辑。如有更正，请追加一条记录。</small>
        <ErrorText message={error} />
        <button className="primary" disabled={busy}>
          保存原话
        </button>
      </form>
    </Modal>
  )
}

function Pager({
  offset,
  move,
  more,
}: {
  offset: number
  move: (offset: number) => void
  more?: boolean
}) {
  if (!offset && !more) return null
  return (
    <div className="bar">
      <button
        type="button"
        disabled={!offset}
        onClick={() => move(offset - 50)}
      >
        上一页
      </button>
      <small>第 {offset / 50 + 1} 页</small>
      <button type="button" disabled={!more} onClick={() => move(offset + 50)}>
        下一页
      </button>
    </div>
  )
}
function resultsPath(
  base: string,
  query: string,
  offset: number,
  mode?: SearchMode,
  review = false,
) {
  return (
    base +
    '/search?q=' +
    encodeURIComponent(query) +
    (query && mode ? '&mode=' + mode : '') +
    (review ? '&state=pending' : '') +
    (offset ? '&offset=' + offset : '')
  )
}

function useSearchInput() {
  const [value, type] = useState('')
  const [composing, compose] = useState(false)
  const [query, search] = useState('')
  const [offset, move] = useState(0)
  useEffect(() => {
    if (composing || value === query) return
    const timer = setTimeout(() => {
      search(value)
      move(0)
    }, 300)
    return () => clearTimeout(timer)
  }, [composing, value, query])
  return {
    query,
    offset,
    move,
    submit(text = value) {
      type(text)
      search(text)
      move(0)
    },
    input: {
      value,
      onChange: (e: React.ChangeEvent<HTMLInputElement>) =>
        type(e.target.value),
      onCompositionStart: () => compose(true),
      onCompositionEnd: () => compose(false),
    },
  }
}

const modes = {
  hybrid: ['混合', '同时匹配关键词和相近含义'],
  keyword: ['关键词', '匹配包含搜索词的内容'],
  semantic: ['语义', '查找含义相近、措辞不同的内容'],
}
function SearchModes({
  mode,
  choose,
  data,
  query,
}: {
  mode?: SearchMode
  choose: (mode: SearchMode) => void
  data?: Results
  query: string
}) {
  // Keep the controls stable while a new page of results is loading.
  const [lastStatus, remember] = useState<Results['semantic_status']>()
  useEffect(() => {
    if (data) remember(data.semantic_status ?? 'disabled')
  }, [data])
  const status = data?.semantic_status ?? lastStatus
  const active = status === 'disabled' ? 'keyword' : (mode ?? 'hybrid')
  const hints = {
    disabled: '本项目未启用语义搜索，仅按关键词匹配。',
    unavailable: '语义搜索暂不可用。',
    indexing: '正在建立语义索引，语义结果可能不完整。',
    ready: modes[active][1],
  }
  const fallback =
    query && active !== 'keyword' && data?.search_mode === 'keyword'

  return (
    <div className="search-options">
      <div role="group" aria-label="搜索方式">
        {(Object.keys(modes) as SearchMode[]).map((key) => (
          <button
            key={key}
            aria-pressed={active === key}
            disabled={!status || (status === 'disabled' && key !== 'keyword')}
            onClick={() => key !== active && choose(key)}
          >
            {modes[key][0]}
          </button>
        ))}
      </div>
      <small role="status" className={status}>
        {data && status && hints[status]}
        {fallback && '本次已改用关键词搜索。'}
      </small>
    </div>
  )
}

function Editor({
  base,
  close,
  done,
  maintainer,
  initial,
}: FormProps & { initial: Extract<Panel, { type: 'edit' }> }) {
  const [title, setTitle] = useState(initial.title || '')
  const [body, setBody] = useState('')
  const [key, lookup] = useState('')
  useEffect(() => {
    const timer = setTimeout(() => lookup(title.trim()), 250)
    return () => clearTimeout(timer)
  }, [title])
  const { data: related, error: checkError } = useGet<
    Pick<Version, 'body' | 'state'>[]
  >(
    key && key === title.trim()
      ? base + '/conflicts?title=' + encodeURIComponent(key)
      : '',
  )
  const changes = related?.filter((v) => v.body.trim() !== body.trim()) || []
  const existing = related?.some((v) => v.state === 'active')
  const [selected, select] = useState<Source[]>(
    initial.record ? [initial.record] : [],
  )
  const { input, query, offset, move } = useSearchInput()
  const { data, error } = useGet<Results>(
    resultsPath(base, query, offset, 'keyword'),
  )
  const action = useAction()
  const records = [
    ...selected,
    ...(data?.records || []).filter(
      (r) => !selected.some((s) => s.id === r.id),
    ),
  ]
  return (
    <Modal
      title={initial.title ? '提出更正' : '新建规则'}
      close={close}
      busy={action.busy}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault()
          const form = new FormData(e.currentTarget)
          const payload = {
            title: String(form.get('title')).trim(),
            body: form.get('body'),
            publish: form.has('publish'),
            record_ids: selected.map((r) => r.id),
          }
          action.run(async () => {
            await api(base + '/versions', payload)
            done(payload.publish ? '规则已发布' : '已提交，等待维护者确认')
          })
        }}
      >
        <label>
          规则标题
          <input
            name="title"
            required
            readOnly={!!initial.title}
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder="相同标题会归入同一条规则"
          />
        </label>
        <label>
          规则内容
          <textarea
            name="body"
            value={body}
            onChange={(e) => setBody(e.target.value)}
            required
            rows={3}
            placeholder="描述一条可独立变更的业务规则"
          />
        </label>
        <label>
          关联原话（已选 {selected.length}）
          <input type="search" {...input} placeholder="搜索原话" />
        </label>
        <div className="choices">
          {records.map((r) => (
            <label className="check" key={r.id}>
              <input
                type="checkbox"
                checked={selected.some((s) => s.id === r.id)}
                onChange={(e) =>
                  select(
                    e.target.checked
                      ? [...selected, r]
                      : selected.filter((s) => s.id !== r.id),
                  )
                }
              />
              <div>
                {meta(r)}
                <div className="text">{r.text}</div>
              </div>
            </label>
          ))}
          {!data ? (
            <Loading error={error} />
          ) : (
            !records.length && <p>未找到原话，请先记录或更换关键词。</p>
          )}
        </div>
        <Pager offset={offset} move={move} more={data?.more} />
        {checkError && (
          <ErrorText message="暂时无法检查同名规则，请在提交前核对版本历史。" />
        )}
        {!!related?.length && (
          <div className="conflict">
            <strong>
              {body.trim() && changes.length
                ? '可能冲突 · 同名规则内容不同'
                : '已有同名规则，请核对后提交'}
            </strong>
            {related.slice(0, 3).map((v, i) => (
              <details key={i}>
                <summary>
                  {states[v.state]} · {v.body.slice(0, 48)}
                </summary>
                <div className="text">{v.body}</div>
              </details>
            ))}
          </div>
        )}
        {maintainer && !initial.title && (
          <label className="check">
            <input
              type="checkbox"
              name="publish"
              disabled={!!existing}
              key={String(!!existing)}
            />
            立即发布（仅限全新标题）
          </label>
        )}
        <ErrorText message={action.error} />
        <button className="primary" disabled={!selected.length || action.busy}>
          提交规则
        </button>
      </form>
    </Modal>
  )
}

function Timeline({
  base,
  close,
  done,
  maintainer,
  panel,
}: FormProps & { panel: Extract<Panel, { type: 'history' }> }) {
  const [revision, reload] = useState(0)
  const { data, error } = useGet<Version[]>(
    base + '/versions?title=' + encodeURIComponent(panel.title),
    revision,
  )
  const current = data?.find((v) => v.state === 'active')
  const pending = data?.find(
    (v) => v.id === panel.candidate?.id && v.state === 'pending',
  )
  const [split, setSplit] = useState('')
  const act = useAction()
  function decide(action: 'approve' | 'reject' | 'split') {
    act.run(async () => {
      try {
        await api(base + '/versions/' + pending!.id + '/decision', {
          action,
          expected_active_id:
            action === 'approve' ? (current?.id ?? null) : undefined,
          title: action === 'split' ? split.trim() : undefined,
        })
      } catch (err) {
        if (
          err instanceof ApiError &&
          (err.status === 404 || (err.status === 409 && action === 'approve'))
        ) {
          reload((n) => n + 1)
        }
        throw err
      }
      done(
        {
          approve: '规则已生效',
          reject: '提议已驳回',
          split: '已拆分并发布新规则',
        }[action],
      )
    })
  }
  return (
    <Modal
      title={panel.candidate ? '核对变更' : '版本历史'}
      close={close}
      busy={act.busy}
    >
      {!data ? (
        <Loading error={error} />
      ) : !panel.candidate ? (
        data.map((v) => <Rule item={v} key={v.id} base={base} />)
      ) : !pending ? (
        <p>该提议已处理，请刷新列表。</p>
      ) : (
        <>
          <div className="compare">
            {current ? (
              <Rule item={current} base={base} />
            ) : (
              <p>此标题暂无生效规则</p>
            )}
            <Rule item={pending} base={base} />
          </div>
          {maintainer && (
            <fieldset disabled={act.busy}>
              <div className="row">
                <button className="primary" onClick={() => decide('approve')}>
                  {current ? '确认替代当前版本' : '确认发布'}
                </button>
                <button className="danger" onClick={() => decide('reject')}>
                  驳回提议
                </button>
              </div>
              <div className="row">
                <input
                  aria-label="拆分标题"
                  placeholder="拆分为独立规则，输入新标题"
                  value={split}
                  onChange={(e) => setSplit(e.target.value)}
                />
                <button
                  disabled={!split.trim()}
                  onClick={() => decide('split')}
                >
                  拆分并发布
                </button>
              </div>
              <ErrorText message={act.error} />
            </fieldset>
          )}
        </>
      )}
    </Modal>
  )
}

export function Knowledge({
  project,
  review,
  sourceId,
}: {
  project: Project
  review: boolean
  sourceId?: string
}) {
  const base = projectPath(project.id)
  const [panel, show] = useState<Panel>()
  const [message, notify] = useState('')
  const [rev, refresh] = useState(0)
  const { input, query, offset, move, submit } = useSearchInput()
  const [mode, setMode] = useState<SearchMode>()
  const [category, setCategory] = useState('')
  const { data: categories = [], error: categoryError } = useGet<string[]>(
    base + '/categories',
    rev,
  )
  const [filter, setFilter] = useState('全部')
  const [chatEnabled, setChatEnabled] = useState(false)
  const maintainer = project.role === 'maintainer'
  const write = maintainer || project.role === 'contributor'
  const source = useGet<Source>(
    sourceId ? base + '/records/' + encodeURIComponent(sourceId) : '',
    rev,
  )
  const { data, error } = useGet<Results>(
    sourceId
      ? ''
      : resultsPath(base, query, offset, review ? 'keyword' : mode, review) +
          (category ? '&category=' + encodeURIComponent(category) : ''),
    rev,
  )
  useEffect(() => {
    if (data) setChatEnabled(!!data.chat_enabled)
  }, [data])
  const versions =
    data?.versions.filter((v) =>
      review ? v.state === 'pending' : filter !== '原话',
    ) || []
  const records = review || filter === '规则' ? [] : data?.records || []
  useEffect(() => {
    const timer = setTimeout(() => notify(''), 3600)
    return () => clearTimeout(timer)
  }, [message])
  const form = {
    base,
    maintainer,
    close: () => show(undefined),
    done: (message: string) => {
      show(undefined)
      notify(message)
      move(0)
      refresh((r) => r + 1)
    },
  }
  function build(r: Source) {
    return (
      write && (
        <div className="row">
          {maintainer && (
            <button
              className="link"
              onClick={() => show({ type: 'category', record: r })}
            >
              修改分类
            </button>
          )}
          <button
            className="link"
            onClick={() => show({ type: 'edit', record: r })}
          >
            <BookOpen />
            基于原话建规则
          </button>
        </div>
      )
    )
  }
  return (
    <section>
      <header>
        <h1>{review ? '待确认' : sourceId ? '原始记录' : '知识库'}</h1>
        {!review && !sourceId && (write || chatEnabled) && (
          <div className="row">
            {chatEnabled && (
              <button onClick={() => show({ type: 'ask' })}>
                <MessagesSquare />
                AI 问答
              </button>
            )}
            {write && (
              <>
                <button onClick={() => show({ type: 'import' })}>
                  <FileUp />
                  批量导入
                </button>
                <button onClick={() => show({ type: 'edit' })}>
                  <Plus />
                  新建规则
                </button>
                <button
                  className="primary"
                  onClick={() => show({ type: 'capture' })}
                >
                  <Quote />
                  记录原话
                </button>
              </>
            )}
          </div>
        )}
      </header>
      {message && (
        <p className="success" role="status">
          {message}
        </p>
      )}
      {sourceId ? (
        <>
          {source.data ? (
            <article>
              <Evidence record={source.data} base={base} />
              <small>记录 ID · {source.data.id}</small>
              {build(source.data)}
            </article>
          ) : (
            <Loading error={source.error} />
          )}
          <a href={'#' + base} className="link">
            返回知识库
          </a>
        </>
      ) : (
        <>
          <div className="search">
            <Search />
            <input
              type="search"
              placeholder={review ? '搜索待确认的规则' : '搜索规则或原话'}
              aria-label="搜索知识库"
              {...input}
            />
            <button
              className="ghost"
              aria-label="刷新"
              onClick={() => {
                if (input.value !== query) submit()
                refresh((r) => r + 1)
              }}
            >
              <RefreshCw />
            </button>
          </div>
          {!review && (
            <SearchModes
              mode={mode}
              data={data}
              query={query}
              choose={(next) => {
                setMode(next)
                if (query || input.value) submit()
              }}
            />
          )}
          <ErrorText message={categoryError} />
          <div className="tabs knowledge-tabs">
            {!review && (
              <>
                {['全部', '规则', '原话'].map((f) => (
                  <button
                    key={f}
                    aria-pressed={filter === f}
                    onClick={() => {
                      setFilter(f)
                      move(0)
                    }}
                  >
                    {f}
                  </button>
                ))}
              </>
            )}
            {(categories.length > 0 || category) && (
              <select
                aria-label="知识分类"
                value={category}
                onChange={(e) => {
                  setCategory(e.target.value)
                  move(0)
                }}
              >
                <option value="">全部分类</option>
                {Array.from(
                  new Set([...categories, ...(category ? [category] : [])]),
                ).map((c) => (
                  <option key={c}>{c}</option>
                ))}
              </select>
            )}
          </div>
          {!data ? (
            <Loading error={error} />
          ) : !versions.length && !records.length ? (
            <div className="empty">
              <LayersArt />
              <h2>
                {offset
                  ? '此页没有匹配的内容'
                  : query
                    ? '没有匹配的内容'
                    : review
                      ? '暂无待确认的规则'
                      : filter === '规则'
                        ? '还没有规则'
                        : filter === '原话'
                          ? '还没有原话'
                          : '从一条原话开始'}
              </h2>
              <p>
                {offset
                  ? '请翻页或更换筛选条件。'
                  : query
                    ? data.search_mode === 'semantic'
                      ? '试试换个说法，或切换到混合搜索。'
                      : '试试更短的关键词。'
                    : review
                      ? '新提交的提议会显示在这里。'
                      : write
                        ? '记录讨论中的原话，再引用它来建立业务规则。'
                        : '团队提交的内容会显示在这里。'}
              </p>
            </div>
          ) : (
            <>
              {versions.map((v) => (
                <Rule key={v.id} item={v} base={base}>
                  <div className="row">
                    {v.state === 'pending' ? (
                      <button
                        className="link"
                        onClick={() =>
                          show({
                            type: 'history',
                            title: v.title,
                            candidate: v,
                          })
                        }
                      >
                        <GitPullRequest />
                        核对变更
                      </button>
                    ) : (
                      write && (
                        <button
                          className="link"
                          onClick={() => show({ type: 'edit', title: v.title })}
                        >
                          <GitPullRequest />
                          提出更正
                        </button>
                      )
                    )}
                    <button
                      className="link"
                      onClick={() => show({ type: 'history', title: v.title })}
                    >
                      <History />
                      版本历史
                    </button>
                  </div>
                </Rule>
              ))}
              {!!records.length && <h3 className="sub">原始记录</h3>}
              {records.map((r) => (
                <article key={r.id}>
                  <Evidence record={r} base={base} />
                  {build(r)}
                </article>
              ))}
            </>
          )}
          <Pager
            offset={offset}
            move={(n) => {
              move(n)
              window.scrollTo(0, 0)
            }}
            more={data?.more}
          />
        </>
      )}
      {panel?.type === 'ask' && (
        <Ask base={base} close={form.close} initial={input.value} />
      )}
      {panel?.type === 'category' && (
        <Classify
          {...form}
          record={panel.record}
          categories={categories}
          done={(msg) => {
            setCategory('')
            form.done(msg)
          }}
        />
      )}
      {panel?.type === 'import' && (
        <Import
          {...form}
          categories={categories}
          done={(msg) => {
            submit('')
            setCategory('')
            setFilter('全部')
            form.done(msg)
          }}
        />
      )}
      {panel?.type === 'capture' && (
        <Capture
          categories={categories}
          {...form}
          saved={() => {
            submit('')
            setCategory('')
            setFilter('全部')
            form.done('原话已保存')
          }}
        />
      )}
      {panel?.type === 'edit' && <Editor {...form} initial={panel} />}
      {panel?.type === 'history' && <Timeline {...form} panel={panel} />}
    </section>
  )
}
