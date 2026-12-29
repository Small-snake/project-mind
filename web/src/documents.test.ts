import { expect, test } from 'vitest'
import { zipSync, strToU8 } from 'fflate'
import { extract } from './documents'

test('Word 保留段落、换行、制表和标点，忽略无关附件', async () => {
  const bytes = zipSync({
    'word/document.xml': strToU8(
      '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>  原话🧾</w:t><w:tab/><w:t>7天</w:t><w:br/><w:t>确认</w:t></w:r></w:p><w:p><w:r><w:t>第二段</w:t></w:r></w:p></w:body></w:document>',
    ),
    'other.txt': strToU8('ignore'),
  })
  expect(await extract(new File([new Uint8Array(bytes)], '会议.docx'))).toBe(
    '  原话🧾\t7天\n确认\n第二段',
  )
})
test('拒绝错误编码和无法识别的文件，避免乱码入库', async () => {
  for (const name of ['bad.md', 'bad.docx', 'bad.doc'])
    await expect(
      extract(new File([new Uint8Array([255, 255])], name)),
    ).rejects.toThrow()
})

test('PDF 字形映射中的康熙部首可通过普通汉字检索，保留全角标点和数字', async () => {
  const { pdfText } = await import('./documents')
  expect(pdfText('来⾃ PDF，７ 天。')).toBe('来自 PDF，７ 天。')
})
