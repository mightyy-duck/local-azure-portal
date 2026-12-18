import { describe, expect, it } from 'vitest'
import { WEB_COLLAPSED, WEB_MENU, joinImage, parseImage } from './webapp'

const regs = ['localhost:32817', 'localhost:5000']
describe('web app image parsing', () => {
  it('splits a portal registry image into registry, image and tag', () => {
    expect(parseImage('localhost:32817/bun/hello:v1', regs)).toEqual({ source: 'acr', registry: 'localhost:32817', image: 'bun/hello', tag: 'v1' })
  })
  it('does not mistake a registry port for a tag, and defaults the tag to latest', () => {
    expect(parseImage('localhost:5000/app', regs)).toEqual({ source: 'acr', registry: 'localhost:5000', image: 'app', tag: 'latest' })
    expect(parseImage('localhost:9999/app', regs)).toEqual({ source: 'other', registry: '', image: 'localhost:9999/app', tag: 'latest' })
  })
  it('treats other registries as free text and round-trips', () => {
    const o = parseImage('docker.io/library/nginx:1.27', regs)
    expect(o).toEqual({ source: 'other', registry: '', image: 'docker.io/library/nginx', tag: '1.27' })
    expect(joinImage(o)).toBe('docker.io/library/nginx:1.27')
    for (const i of ['localhost:32817/bun/hello:v1', 'nginx:alpine', 'localhost:5000/a/b/c:t']) expect(joinImage(parseImage(i, regs))).toBe(i)
  })
})
describe('web app menu', () => {
  it('has unique keys and only known collapsed groups', () => {
    const keys = WEB_MENU.map(m => m.key)
    expect(new Set(keys).size).toBe(keys.length)
    const groups = new Set(WEB_MENU.map(m => m.group))
    for (const g of WEB_COLLAPSED) expect(groups.has(g)).toBe(true)
  })
  it('includes the pages the real portal shows', () => {
    const titles = WEB_MENU.map(m => m.title)
    for (const t of ['Overview', 'Deployment Center', 'Environment variables', 'Authentication', 'Log stream']) expect(titles).toContain(t)
  })
})
