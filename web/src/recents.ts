/** Search history, recent services and recent resources (kept in localStorage, like the portal's search box). */
export interface RecentService { to: string; params?: Record<string, string>; search?: Record<string, string>; title: string; icon: string }
export interface RecentResource { id: string; name: string; type: string }

function read<T>(k: string): T[] { try { return JSON.parse(localStorage.getItem(k) ?? '[]') } catch { return [] } }
function push<T>(k: string, v: T, same: (a: T) => boolean, max: number) {
  localStorage.setItem(k, JSON.stringify([v, ...read<T>(k).filter(a => !same(a))].slice(0, max)))
  window.dispatchEvent(new Event('recents-changed'))
}
export const history = () => read<string>('search-history')
export const addHistory = (q: string) => q.trim() && push<string>('search-history', q.trim(), a => a === q.trim(), 5)
export const clearHistory = () => { localStorage.removeItem('search-history'); window.dispatchEvent(new Event('recents-changed')) }
// entries saved before App Service and Function App were split pointed at the combined service: drop them
export const recentServices = () => read<RecentService>('recent-services').filter(s => s.icon.toLowerCase() !== 'microsoft.web/sites')
export const addService = (s: RecentService) => push('recent-services', s, a => a.to === s.to && JSON.stringify(a.params) === JSON.stringify(s.params) && JSON.stringify(a.search) === JSON.stringify(s.search), 8)
export const recentResources = () => read<RecentResource>('recent-resources')
export const addResource = (r: RecentResource) => push('recent-resources', r, a => a.id.toLowerCase() === r.id.toLowerCase(), 8)
