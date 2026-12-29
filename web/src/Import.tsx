import { useState } from 'react'
import { api, useAction } from './api'
import { extract, bytes } from './documents'
import { Modal, ErrorText } from './ui'

export function Category({
  categories,
  initial = '',
}: {
  categories: string[]
  initial?: string
}) {
  return (
    <label>
      分类（可选）
      <input
        name="category"
        list="category-options"
        maxLength={40}
        placeholder="选择已有分类，或输入新分类"
        defaultValue={initial}
      />
      <datalist id="category-options">
        {categories.map((name) => (
          <option key={name} value={name} />
        ))}
      </datalist>
    </label>
  )
}

interface FileText {
  source: string
  text: string
}
export function Import({
  base,
  categories,
  close,
  done,
}: {
  base: string
  categories: string[]
  close: () => void
  done: (message: string) => void
}) {
  const [docs, setDocs] = useState<FileText[]>([])
  const [reading, progress] = useState('')
  const { run, error, busy } = useAction()
  function preview(files: File[]) {
    setDocs([])
    run(async () => {
      if (!files.length || files.length > 20)
        throw Error('每批请选择 1 至 20 份文档')
      let size = 0
      const results: FileText[] = []
      try {
        for (const file of files) {
          progress(file.name)
          try {
            const text = await extract(file)
            size += bytes(text)
            if (size > 1024 * 1024)
              throw Error('本批文字超过 1 MiB，请分批导入')
            results.push({ source: file.name, text })
          } catch (e) {
            throw Error(file.name + ' · ' + (e as Error).message)
          }
        }
        setDocs(results)
      } finally {
        progress('')
      }
    })
  }
  return (
    <Modal title="批量导入" busy={busy} close={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          const category =
            String(
              new FormData(e.currentTarget).get('category') || '',
            ).trim() || undefined
          run(async () => {
            const report = await api<{ documents: number; records: string[] }>(
              base + '/import',
              { documents: docs.map((d) => ({ ...d, category })) },
            )
            done(
              '已导入 ' +
                report.documents +
                ' 份文档，共 ' +
                report.records.length +
                ' 条原文',
            )
          })
        }}
      >
        <p>
          支持 UTF-8 Markdown、Word（.docx）和文字版 PDF。每批最多 20
          份，单文件最大 10 MiB，提取文字合计最多 1 MiB。
        </p>
        <label>
          选择文档
          <input
            type="file"
            multiple
            accept=".md,.markdown,.docx,.pdf"
            disabled={busy}
            onChange={(e) => {
              preview(Array.from(e.target.files || []))
              e.target.value = ''
            }}
          />
        </label>
        <Category categories={categories} />
        {reading && <p role="status">读取中 · {reading}</p>}
        {!!docs.length && (
          <div className="file-preview">
            <small>
              展开核对提取结果。图片、页眉及复杂排版可能丢失。仅保存文字和文件名，超长原文分段保存，重复导入会新增记录。
            </small>
            {docs.map(({ source, text }, i) => (
              <details key={i}>
                <summary>
                  <strong>{source}</strong> · {Math.ceil(bytes(text) / 1024)}{' '}
                  KiB
                </summary>
                <div className="text">{text}</div>
              </details>
            ))}
          </div>
        )}
        <ErrorText message={error} />
        <button disabled={busy || !docs.length} className="primary">
          {busy && !reading ? '正在导入…' : '确认导入'}
        </button>
      </form>
    </Modal>
  )
}
