import { useState } from 'react'
import { api, useAction, useGet, type Project } from './api'
import { Modal, ErrorText, Loading } from './ui'

interface Settings {
  base_url: string
  model: string
  has_key: boolean
  managed: boolean
  projects: string[]
}

export function ChatSettings({
  projects,
  close,
}: {
  projects: Project[]
  close: () => void
}) {
  const { data, error } = useGet<Settings>('/settings/chat')
  const action = useAction()
  const [clear, setClear] = useState(false)
  const [saved, setSaved] = useState(false)
  const [models, setModels] = useState<string[]>()
  const [selection, setSelection] = useState<string>()
  const [loading, setLoading] = useState(false)
  const [listError, setListError] = useState('')
  const [manual, setManual] = useState(false)
  const options = models ?? (data?.model ? [data.model] : [])
  const selected = selection ?? data?.model ?? ''
  const locked = data?.managed || action.busy || loading

  function resetList() {
    setModels([])
    setSelection('')
    setManual(false)
    setListError('')
  }

  function connection(values: FormData) {
    return {
      base_url: values.get('base_url'),
      key: clear ? '' : values.get('key') || undefined,
    }
  }

  async function fetchModels(form: HTMLFormElement) {
    const address = form.elements.namedItem('base_url') as HTMLInputElement
    if (!address.reportValidity() || locked) return
    const values = new FormData(form)
    setLoading(true)
    setListError('')
    try {
      const result = await api<{ models: string[] }>(
        '/settings/chat/models',
        connection(values),
      )
      setManual(false)
      setModels(result.models)
      setSelection(result.models.includes(selected) ? selected : '')
    } catch (e) {
      setListError((e as Error).message)
    } finally {
      setLoading(false)
    }
  }
  return (
    <Modal title="模型设置" close={close} busy={action.busy}>
      {error ? (
        <ErrorText message={error} />
      ) : !data ? (
        <Loading />
      ) : saved ? (
        <>
          <p>设置已保存。进入已勾选项目的知识库，点击「AI 问答」即可提问。</p>
          <button className="primary" onClick={close}>
            完成
          </button>
        </>
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            if (locked || !selected.trim()) return
            const values = new FormData(e.currentTarget)
            action.run(async () => {
              await api('/settings/chat', {
                ...connection(values),
                model: selected,
                projects: values.getAll('project'),
              })
              setSaved(true)
            })
          }}
        >
          {data.managed && <p>由服务器配置管理，当前只能查看。</p>}
          <label>
            OpenAI 兼容接口地址
            <input
              type="url"
              name="base_url"
              placeholder="https://ai.company.com/v1"
              defaultValue={data.base_url}
              disabled={locked}
              onChange={resetList}
              required
            />
          </label>
          <label>
            API Key（可选）
            <input
              name="key"
              type="password"
              autoComplete="new-password"
              placeholder={
                data.has_key
                  ? '已设置，留空保留。更换地址需重填或清除'
                  : '无需认证时留空'
              }
              disabled={clear || locked}
              onChange={resetList}
            />
          </label>
          {data.has_key && !data.managed && (
            <label className="check">
              <input
                type="checkbox"
                checked={clear}
                disabled={locked}
                onChange={(e) => {
                  setClear(e.target.checked)
                  resetList()
                }}
              />
              清除已保存的密钥
            </label>
          )}
          <div>
            <div className="bar model-heading">
              <label htmlFor="chat-model">问答模型</label>
              {!data.managed && (
                <button
                  type="button"
                  disabled={locked}
                  onClick={(e) => fetchModels(e.currentTarget.form!)}
                >
                  {loading
                    ? '正在获取…'
                    : models?.length
                      ? '刷新模型'
                      : '获取模型'}
                </button>
              )}
            </div>
            {manual ? (
              <input
                id="chat-model"
                name="model"
                value={selected}
                placeholder="输入服务商提供的模型 ID"
                required
                disabled={locked}
                onChange={(e) => setSelection(e.target.value)}
              />
            ) : (
              <select
                id="chat-model"
                name="model"
                value={selected}
                onChange={(e) => setSelection(e.target.value)}
                disabled={locked || !options.length}
                required
              >
                <option value="" disabled>
                  {options.length ? '请选择问答模型' : '请先获取模型列表'}
                </option>
                {options.map((id) => (
                  <option key={id} value={id}>
                    {id}
                  </option>
                ))}
              </select>
            )}
            {listError && (
              <>
                <ErrorText message={listError} />
                {!manual && (
                  <button
                    type="button"
                    className="link"
                    onClick={() => setManual(true)}
                  >
                    服务不提供列表？手动填写
                  </button>
                )}
              </>
            )}
            {models?.length && !listError ? (
              <small role="status">
                找到 {models.length} 个模型，请选择支持对话的模型。
              </small>
            ) : null}
          </div>
          <fieldset disabled={data.managed || action.busy}>
            <legend>允许使用 AI 问答的项目</legend>
            <p>
              提问时会将问题和匹配的项目原文发给上述模型。全部取消勾选可关闭问答。
            </p>
            {!projects.length && <p>请先新建项目。</p>}
            <div className="choices">
              {projects.map((p) => (
                <label key={p.id} className="check">
                  <input
                    type="checkbox"
                    name="project"
                    value={p.id}
                    defaultChecked={data.projects.includes(p.id)}
                  />
                  {p.name}
                </label>
              ))}
            </div>
          </fieldset>
          <ErrorText message={action.error} />
          {!data.managed && (
            <button className="primary" disabled={locked || !selected.trim()}>
              保存设置
            </button>
          )}
        </form>
      )}
    </Modal>
  )
}
