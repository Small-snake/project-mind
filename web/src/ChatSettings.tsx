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
            if (data.managed) return
            const values = new FormData(e.currentTarget)
            action.run(async () => {
              await api('/settings/chat', {
                base_url: values.get('base_url'),
                model: values.get('model'),
                key: clear ? '' : values.get('key') || undefined,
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
              disabled={data.managed}
              required
            />
          </label>
          <label>
            模型名称
            <input
              name="model"
              placeholder="填写服务提供的模型 ID"
              defaultValue={data.model}
              disabled={data.managed}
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
              disabled={clear || data.managed}
            />
          </label>
          {data.has_key && !data.managed && (
            <label className="check">
              <input
                type="checkbox"
                checked={clear}
                onChange={(e) => setClear(e.target.checked)}
              />
              清除已保存的密钥
            </label>
          )}
          <fieldset disabled={data.managed}>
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
            <button className="primary" disabled={action.busy}>
              保存设置
            </button>
          )}
        </form>
      )}
    </Modal>
  )
}
