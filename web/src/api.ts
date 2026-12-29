import { useEffect, useState } from 'react'

export const roles = {
  maintainer: '维护者',
  contributor: '贡献者',
  reader: '读者',
  none: '未加入',
}
export type Role = keyof typeof roles
export interface Project {
  id: string
  name: string
  role: Role
}
export interface User {
  username: string
  admin: boolean
  projects: Project[]
}
export interface Source {
  id: string
  text: string
  category?: string | null
  excerpt_start?: number
  excerpt_end?: number
  source: string
  author: string
  created_at: string
}
export interface Version {
  id: string
  title: string
  body: string
  state: 'active' | 'pending' | 'superseded' | 'rejected'
  author: string
  created_at: string
  conflict?: boolean
  evidence: Source[]
}
export type SearchMode = 'hybrid' | 'keyword' | 'semantic'
export interface Results {
  chat_enabled?: boolean
  records: Source[]
  versions: Version[]
  more?: boolean
  search_mode: SearchMode
  semantic_status: 'disabled' | 'ready' | 'indexing' | 'unavailable'
}
export function projectPath(id: string) {
  return '/projects/' + encodeURIComponent(id)
}

export class ApiError extends Error {
  readonly status: number
  constructor(message: string, status: number) {
    super(message)
    this.status = status
  }
}

export async function api<T>(
  path: string,
  body?: object,
  method = body ? 'POST' : 'GET',
): Promise<T> {
  const token = sessionStorage.getItem('session')
  const headers = new Headers()
  if (token) headers.set('Authorization', 'Bearer ' + token)
  if (body) headers.set('Content-Type', 'application/json')
  let res: Response
  try {
    res = await fetch('/api' + path, {
      method,
      headers,
      body: JSON.stringify(body),
      cache: 'no-store',
    })
  } catch {
    throw new Error('连接服务失败，请检查网络后重试。')
  }
  const data = await res.json().catch(() => null)
  if (!res.ok) {
    if (
      token &&
      token === sessionStorage.getItem('session') &&
      res.status === 401
    )
      window.dispatchEvent(new Event('expired'))
    throw new ApiError(
      data?.error || '请求失败（' + res.status + '）',
      res.status,
    )
  }
  if (data === null) throw new Error('服务返回异常，请检查部署。')
  return data
}

export function useGet<T>(
  path: string,
  revision = 0,
): { data?: T; error?: string } {
  const key = JSON.stringify([path, revision])
  const [state, set] = useState<{ key: string; data?: T; error?: string }>({
    key: '',
  })
  useEffect(() => {
    let live = true
    if (path)
      api<T>(path).then(
        (data) => live && set({ key, data }),
        (e) => live && set({ key, error: e.message }),
      )
    return () => {
      live = false
    }
  }, [key, path])
  return state.key === key ? state : {}
}

export function useAction() {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  async function run(fn: () => Promise<void>) {
    if (busy) return
    setBusy(true)
    setError('')
    try {
      await fn()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }
  return { run, busy, error }
}
