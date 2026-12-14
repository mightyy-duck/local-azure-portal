import { useSyncExternalStore } from 'react'
import { webDarkTheme, webLightTheme } from '@fluentui/react-components'

type Mode = 'light' | 'dark'
let mode: Mode = (localStorage.getItem('theme') as Mode) ?? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')
const ls = new Set<() => void>()
export const toggleTheme = () => { mode = mode === 'dark' ? 'light' : 'dark'; localStorage.setItem('theme', mode); ls.forEach(l => l()) }
export function useTheme() {
  const m = useSyncExternalStore(cb => { ls.add(cb); return () => ls.delete(cb) }, () => mode)
  return { mode: m, theme: m === 'dark' ? webDarkTheme : webLightTheme }
}
