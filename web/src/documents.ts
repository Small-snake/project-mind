// Extract locally. Do not render document HTML, follow links, or upload source files.
const mib = 1024 * 1024
export const bytes = (s: string) => new TextEncoder().encode(s).length
function read(file: File) {
  return new Promise<Uint8Array>((resolve, reject) => {
    const reader = new FileReader()
    reader.onerror = () => reject(Error('文件读取失败'))
    reader.onload = () => resolve(new Uint8Array(reader.result as ArrayBuffer))
    reader.readAsArrayBuffer(file)
  })
}
async function word(data: Uint8Array) {
  const { Unzip, UnzipInflate } = await import('fflate')
  let found = false,
    complete = false,
    size = 0
  const decoder = new TextDecoder('utf-8', { fatal: true })
  let xml = ''
  const zip = new Unzip((entry) => {
    if (entry.name !== 'word/document.xml') return
    if (found) throw Error('文档包含多个正文')
    found = true
    entry.ondata = (err, chunk, last) => {
      if (err) throw err
      size += chunk.length
      if (size > 8 * mib) throw Error('Word 正文过大，请拆分文件')
      xml += decoder.decode(chunk, { stream: !last })
      complete = last
    }
    entry.start()
  })
  zip.register(UnzipInflate)
  for (let i = 0; i < data.length; i += 4096)
    zip.push(data.subarray(i, i + 4096), i + 4096 >= data.length)
  if (!complete || xml.includes('<!DOCTYPE'))
    throw Error('无法读取 Word 正文，请另存为 .docx')
  const doc = new DOMParser().parseFromString(xml, 'application/xml')
  const ns = doc.documentElement.namespaceURI
  if (
    !ns ||
    ![
      'http://schemas.openxmlformats.org/wordprocessingml/2006/main',
      'http://purl.oclc.org/ooxml/wordprocessingml/main',
    ].includes(ns)
  )
    throw Error('Word 正文格式异常')
  const paragraphs = Array.from(doc.getElementsByTagNameNS(ns, 'p'))
  return paragraphs
    .map((p) => {
      let line = ''
      for (const node of p.getElementsByTagNameNS(ns, '*')) {
        if (node.localName === 't') line += node.textContent
        if (node.localName === 'tab') line += '\t'
        if (node.localName === 'br' || node.localName === 'cr') line += '\n'
      }
      return line
    })
    .join('\n')
}

// Some PDF font maps use Kangxi radicals for ordinary Han characters.
// Restrict normalization to those glyphs so prices and punctuation stay intact.
export function pdfText(text: string) {
  return text.replace(/[\u2F00-\u2FD5]/gu, (c) => c.normalize('NFKC'))
}

async function pdf(data: Uint8Array) {
  const [lib, worker] = await Promise.all([
    import('pdfjs-dist'),
    import('pdfjs-dist/build/pdf.worker.min.mjs?url'),
  ])
  lib.GlobalWorkerOptions.workerSrc = worker.default
  const assets =
    location.origin + (import.meta.env.DEV ? '/node_modules/pdfjs-dist' : '')
  const task = lib.getDocument({
    data,
    useWasm: false,
    disableFontFace: true,
    stopAtErrors: true,
    cMapUrl: assets + '/cmaps/',
    standardFontDataUrl: assets + '/standard_fonts/',
  })
  try {
    const doc = await task.promise
    if (doc.numPages > 300) throw Error('PDF 超过 300 页，请拆分文件')
    const pages: string[] = []
    let length = 0
    for (let n = 1; n <= doc.numPages; n++) {
      const page = await doc.getPage(n)
      const content = await page.getTextContent({ disableNormalization: true })
      const text = content.items
        .map((item) =>
          'str' in item ? pdfText(item.str) + (item.hasEOL ? '\n' : '') : '',
        )
        .join('')
      length += bytes(text)
      if (length > mib) throw Error('PDF 正文过长，请拆分文件')
      pages.push(text)
      page.cleanup()
    }
    return pages.join('\n')
  } finally {
    await task.destroy()
  }
}

export async function extract(file: File): Promise<string> {
  if (file.size > 10 * mib) throw Error('文件超过 10 MiB')
  if (file.name.length > 140) throw Error('文件名过长，请缩短后重试')
  const data = await read(file)
  const ext = file.name.toLowerCase().split('.').pop()
  let text: string
  switch (ext) {
    case 'docx':
      text = await word(data)
      break
    case 'pdf':
      text = await pdf(data)
      break
    case 'md':
    case 'markdown':
      text = new TextDecoder('utf-8', { fatal: true }).decode(data)
      break
    default:
      throw Error('请使用 .md、.markdown、.docx 或 .pdf 文件')
  }
  if (!text.trim() || text.includes('\0'))
    throw Error('无有效文字。扫描件请先做 OCR 识别')
  return text
}
