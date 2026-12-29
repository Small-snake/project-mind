import { cpSync } from 'node:fs'

// Serve Chinese character maps locally, including in offline deployments.
for (const folder of ['cmaps', 'standard_fonts']) {
  cpSync('node_modules/pdfjs-dist/' + folder, 'dist/' + folder, { recursive: true })
}
