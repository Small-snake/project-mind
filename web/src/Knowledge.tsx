import { useEffect, useState } from 'react'
import {
  BookOpen,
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
  projectPath,
  useAction,
  useGet,
  type Project,
  type Source,
  type Version,
  type Results,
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
  return (
    <blockquote>
      <div className="row">
        <Quote />
        <strong>{record.source}</strong>
        {meta(record)}
      </div>
      <div className="text">{record.text}</div>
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
  | { type: 'capture' }
  | { type: 'edit'; record?: Source; title?: string }
  | { type: 'history'; title: string; candidate?: Version }
type FormProps = {
  base: string
  close: () => void
  done: (message: string) => void
  maintainer: boolean
}

function Capture({
  base,
  close,
  saved,
}: Pick<FormProps, 'base' | 'close'> & { saved: (r: Source) => void }) {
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
            saved(await api<Source>(base + '/records', { text, source })),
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
  review = false,
) {
  return (
    base +
    '/search?q=' +
    encodeURIComponent(query) +
    (review ? '&state=pending' : '') +
    (offset ? '&offset=' + offset : '')
  )
}

function Editor({
  base,
  close,
  done,
  maintainer,
  initial,
}: FormProps & { initial: Extract<Panel, { type: 'edit' }> }) {
  const [selected, select] = useState<Source[]>(
    initial.record ? [initial.record] : [],
  )
  const [query, setQuery] = useState('')
  const [offset, move] = useState(0)
  const { data, error } = useGet<Results>(resultsPath(base, query, offset))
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
            defaultValue={initial.title}
            placeholder="相同标题会归入同一条规则"
          />
        </label>
        <label>
          规则内容
          <textarea
            name="body"
            required
            rows={3}
            placeholder="描述一条可独立变更的业务规则"
          />
        </label>
        <label>
          关联原话（已选 {selected.length}）
          <input
            type="search"
            value={query}
            onChange={(e) => {
              move(0)
              setQuery(e.target.value)
            }}
            placeholder="搜索原话"
          />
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
        {maintainer && !initial.title && (
          <label className="check">
            <input type="checkbox" name="publish" />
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
  const { data, error } = useGet<Version[]>(
    base + '/versions?title=' + encodeURIComponent(panel.title),
  )
  const current = data?.find((v) => v.state === 'active')
  const pending = data?.find(
    (v) => v.id === panel.candidate?.id && v.state === 'pending',
  )
  const [split, setSplit] = useState('')
  const act = useAction()
  function decide(action: 'approve' | 'reject' | 'split') {
    act.run(async () => {
      await api(base + '/versions/' + pending!.id + '/decision', {
        action,
        title: action === 'split' ? split.trim() : undefined,
      })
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
  const [query, search] = useState('')
  const [filter, setFilter] = useState('全部')
  const [keyword, type] = useState('')
  const maintainer = project.role === 'maintainer'
  const write = maintainer || project.role === 'contributor'
  const source = useGet<Source>(
    sourceId ? base + '/records/' + encodeURIComponent(sourceId) : '',
  )
  const [offset, move] = useState(0)
  const { data, error } = useGet<Results>(
    sourceId ? '' : resultsPath(base, query, offset, review),
    rev,
  )
  const versions =
    data?.versions.filter((v) =>
      review ? v.state === 'pending' : filter !== '原话',
    ) || []
  const records = review || filter === '规则' ? [] : data?.records || []
  useEffect(() => {
    const timer = setTimeout(() => {
      search(keyword)
      move(0)
    }, 250)
    return () => clearTimeout(timer)
  }, [keyword])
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
        <button
          className="link"
          onClick={() => show({ type: 'edit', record: r })}
        >
          <BookOpen />
          基于原话建规则
        </button>
      )
    )
  }
  return (
    <section>
      <header>
        <h1>{review ? '待确认' : sourceId ? '原始记录' : '知识库'}</h1>
        {!review && !sourceId && write && (
          <div className="row">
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
              placeholder="搜索本项目的规则、内容或原话"
              aria-label="搜索知识库"
              value={keyword}
              onChange={(e) => type(e.target.value)}
            />
            <button
              className="ghost"
              aria-label="刷新"
              onClick={() => refresh((r) => r + 1)}
            >
              <RefreshCw />
            </button>
          </div>
          {!review && (
            <div className="tabs">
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
            </div>
          )}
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
                    ? '试试更短的关键词。'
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
      {panel?.type === 'capture' && (
        <Capture
          {...form}
          saved={() => {
            type('')
            search('')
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
