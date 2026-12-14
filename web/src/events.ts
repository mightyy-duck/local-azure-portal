import { useSyncExternalStore } from 'react'
import type { QueryClient } from '@tanstack/react-query'

export interface Notice { id: number; level: 'info' | 'success' | 'error'; title: string; message: string; time: number; read: boolean }

let notices: Notice[] = []
let seq = 0
const listeners = new Set<() => void>()
const emit = () => { notices = [...notices]; listeners.forEach(l => l()) }

export function notify(level: Notice['level'], title: string, message = '') {
  notices = [{ id: ++seq, level, title, message, time: Date.now(), read: false }, ...notices].slice(0, 50)
  emit()
}
export function markAllRead() { notices.forEach(n => (n.read = true)); emit() }
export function clearNotices() { notices = []; emit() }
export function useNotices() {
  return useSyncExternalStore(
    cb => { listeners.add(cb); return () => listeners.delete(cb) },
    () => notices,
  )
}

/** Progress lines per resource id (image pull etc.), shown on the resource page while creating. */
const progress = new Map<string, string>()
const plisteners = new Set<() => void>()
export function useProgress(id: string) {
  return useSyncExternalStore(
    cb => { plisteners.add(cb); return () => plisteners.delete(cb) },
    () => progress.get(id.toLowerCase()) ?? '',
  )
}

/** Connect to the SSE stream; invalidate queries and raise notifications. */
export function connectEvents(qc: QueryClient) {
  const es = new EventSource('/api/events')
  const handle = (ev: MessageEvent) => {
    const e = JSON.parse(ev.data) as { kind: string; resource_id: string; data: any }
    const name = e.resource_id.split('/').pop()
    if (e.kind === 'progress') {
      progress.set(e.resource_id.toLowerCase(), e.data.message)
      plisteners.forEach(l => l())
      return
    }
    qc.invalidateQueries({ queryKey: ['resources'] })
    qc.invalidateQueries({ queryKey: ['resource', e.resource_id.toLowerCase()] })
    qc.invalidateQueries({ queryKey: ['operations'] })
    if (e.kind === 'operation' && e.data.status && e.data.status !== 'InProgress') {
      const ok = e.data.status === 'Succeeded'
      notify(ok ? 'success' : 'error', `${e.data.kind} ${ok ? 'succeeded' : 'failed'}: ${name}`, ok ? '' : e.data.message)
    }
  }
  ;['resource', 'operation', 'progress'].forEach(k => es.addEventListener(k, handle as EventListener))
  return () => es.close()
}
