import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Check, Copy, X } from 'lucide-react'
export function Brand() {
  return (
    <a className="brand" href="#/">
      <img width="34" height="34" alt="" src="/mark.svg" />
      ProjectMind
    </a>
  )
}
export function ErrorText({ message }: { message?: string }) {
  return message ? <p role="alert">{message}</p> : null
}
export function Loading({ error }: { error?: string }) {
  return error ? <ErrorText message={error} /> : <p role="status">正在加载…</p>
}
export function CopyText({
  text,
  label = '复制',
}: {
  text: string
  label?: string
}) {
  const [state, set] = useState('')
  return (
    <button
      type="button"
      className="link"
      onClick={async () => {
        try {
          await navigator.clipboard.writeText(text)
          set('已复制')
        } catch {
          window.prompt('请手动复制', text)
        }
        setTimeout(() => set(''), 1800)
      }}
    >
      {state ? <Check /> : <Copy />}
      {state || label}
    </button>
  )
}
export function Modal({
  title,
  close,
  children,
  busy = false,
}: {
  title: string
  close: () => void
  children: ReactNode
  busy?: boolean
}) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const el = ref.current!
    el.showModal?.()
    return () => el.close?.()
  }, [])
  return (
    <dialog
      ref={ref}
      aria-label={title}
      onCancel={(e) => {
        e.preventDefault()
        if (!busy) close()
      }}
    >
      <div className="bar">
        <h2>{title}</h2>
        <button
          type="button"
          className="ghost"
          disabled={busy}
          aria-label="关闭"
          onClick={close}
        >
          <X />
        </button>
      </div>
      {children}
    </dialog>
  )
}

export function LayersArt() {
  return (
    <svg className="art" viewBox="0 0 460 330" fill="none" aria-hidden="true">
      <defs>
        <pattern id="dots" width="8" height="8" patternUnits="userSpaceOnUse">
          <circle cx="2" cy="2" r="1.1" fill="#27534a" />
        </pattern>
        <g id="sheet" stroke="#194f43" strokeWidth="2" strokeLinejoin="round">
          <path d="M58 92v10l167 91 177-94V89" fill="#82b8a8" />
          <path d="M58 92 230 4l172 85-177 94Z" />
        </g>
      </defs>
      <path
        d="m18 231 213-115 210 108-210 104Z"
        fill="url(#dots)"
        opacity=".44"
      />
      <use href="#sheet" y="111" fill="#b0d6c6" />
      <use href="#sheet" y="55" fill="#c4fa76" />
      <use href="#sheet" fill="#fffef7" />
      <g transform="matrix(1 .50 -1 .52 231 29)" fill="#194f43">
        <rect width="46" height="45" rx="5" fill="#194f43" />
        <path
          d="M9 13h11v12l-6 8h-5l4-8H9zm17 0h11v12l-6 8h-5l4-8h-4z"
          fill="#c4fa76"
        />
        <rect x="58" y="8" width="68" height="7" rx="3" />
        <rect x="58" y="25" width="45" height="7" rx="3" />
        {[61, 79, 97, 115].map((y) => (
          <rect
            key={y}
            y={y}
            width={y === 115 ? 84 : 126}
            height="6"
            rx="3"
            opacity=".43"
          />
        ))}
      </g>
      <path
        d="M58 92v111M402 89v111M225 183v111"
        stroke="#194f43"
        strokeDasharray="4 5"
        strokeWidth="2"
      />
      <path
        d="M343 9q0 28 25 28-25 0-25 28 0-28-25-28 25 0 25-28Z"
        fill="#c4fa76"
        stroke="#194f43"
        strokeWidth="2"
      />
      <circle cx="98" cy="36" r="6" fill="#194f43" />
    </svg>
  )
}
