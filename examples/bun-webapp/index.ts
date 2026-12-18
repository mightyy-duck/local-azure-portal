// Notes: a tiny Bun web app with a UI, storing notes in Azure Cosmos DB (the portal's emulator).
// App settings (set by deploy.sh, editable under Environment variables in the portal):
//   COSMOS_ENDPOINT, COSMOS_KEY, COSMOS_DATABASE (default "notes"), COSMOS_CONTAINER (default "items")
import { CosmosClient, type Container } from '@azure/cosmos'
import { hostname } from 'node:os'

const port = Number(process.env.PORT ?? 3000)
const { COSMOS_ENDPOINT: endpoint, COSMOS_KEY: key } = process.env
const dbName = process.env.COSMOS_DATABASE ?? 'notes'
const containerName = process.env.COSMOS_CONTAINER ?? 'items'

let container: Promise<Container> | undefined
/** Connects on first use and retries on the next request if Cosmos is not reachable yet. */
function cosmos(): Promise<Container> {
  if (!endpoint || !key) return Promise.reject(new Error('COSMOS_ENDPOINT and COSMOS_KEY are not set (Environment variables page).'))
  container ??= (async () => {
    // the emulator advertises "localhost" to SDKs, which is wrong from inside a container: keep the endpoint we were given
    const client = new CosmosClient({ endpoint, key, connectionPolicy: { enableEndpointDiscovery: false } })
    const { database } = await client.databases.createIfNotExists({ id: dbName })
    const { container } = await database.containers.createIfNotExists({ id: containerName, partitionKey: { paths: ['/id'] } })
    return container
  })().catch(e => { container = undefined; throw e })
  return container
}

const json = (data: unknown, status = 200) => Response.json(data, { status })

Bun.serve({
  port,
  async fetch(req) {
    const url = new URL(req.url)
    try {
      if (url.pathname === '/healthz') return new Response('ok')
      if (url.pathname === '/api/status') {
        await cosmos()
        return json({ connected: true, endpoint, database: dbName, container: containerName, bun: Bun.version, instance: hostname() })
      }
      if (url.pathname === '/api/notes' && req.method === 'GET') {
        const { resources } = await (await cosmos()).items.query('SELECT * FROM c ORDER BY c._ts DESC').fetchAll()
        return json(resources)
      }
      if (url.pathname === '/api/notes' && req.method === 'POST') {
        const { text } = (await req.json()) as { text?: string }
        if (!text?.trim()) return json({ error: 'text is required' }, 400)
        const note = { id: crypto.randomUUID(), text: text.trim(), done: false, created: new Date().toISOString() }
        await (await cosmos()).items.create(note)
        return json(note, 201)
      }
      const m = url.pathname.match(/^\/api\/notes\/([\w-]+)$/)
      if (m && req.method === 'PATCH') {
        const item = (await cosmos()).item(m[1], m[1])
        const { resource } = await item.read()
        if (!resource) return json({ error: 'not found' }, 404)
        const { resource: saved } = await item.replace({ ...resource, done: !resource.done })
        return json(saved)
      }
      if (m && req.method === 'DELETE') {
        await (await cosmos()).item(m[1], m[1]).delete()
        return new Response(null, { status: 204 })
      }
      if (url.pathname === '/') return new Response(PAGE, { headers: { 'content-type': 'text/html; charset=utf-8' } })
      return json({ error: 'not found' }, 404)
    } catch (e) {
      return json({ error: (e as Error).message }, 500)
    }
  },
})
console.log(`notes listening on :${port}, cosmos endpoint: ${endpoint ?? '(not set)'}`)

const PAGE = /* html */ `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Notes on Bun + Cosmos DB</title>
<style>
  :root { color-scheme: light dark; --fg:#1b1b1f; --bg:#f6f6f4; --card:#fff; --line:#dcdcd6; --accent:#0f6cbd; --ok:#107c10; --bad:#c50f1f; }
  @media (prefers-color-scheme: dark) { :root { --fg:#ececec; --bg:#16171a; --card:#202226; --line:#33363c; --accent:#4da3ff; --ok:#6ccb5f; --bad:#ff6b6b; } }
  * { box-sizing: border-box } body { margin:0; background:var(--bg); color:var(--fg); font:16px/1.5 system-ui,sans-serif }
  main { max-width: 640px; margin: 0 auto; padding: 32px 16px 64px }
  h1 { font-size: 1.6rem; margin: 0 0 4px } .sub { color: #888; margin: 0 0 20px }
  #status { display:inline-flex; gap:8px; align-items:center; padding:4px 10px; border:1px solid var(--line); border-radius:999px; font-size:.85rem; background:var(--card) }
  #status i { width:9px; height:9px; border-radius:50%; background:#999 } #status.ok i { background:var(--ok) } #status.bad i { background:var(--bad) }
  form { display:flex; gap:8px; margin:20px 0 } input[type=text] { flex:1; padding:10px 12px; font:inherit; color:inherit; background:var(--card); border:1px solid var(--line); border-radius:6px }
  button { padding:10px 16px; font:inherit; border:0; border-radius:6px; background:var(--accent); color:#fff; cursor:pointer } button.ghost { background:transparent; color:var(--bad); padding:4px 8px }
  ul { list-style:none; margin:0; padding:0; border:1px solid var(--line); border-radius:8px; background:var(--card) } li { display:flex; gap:10px; align-items:center; padding:10px 12px; border-bottom:1px solid var(--line) } li:last-child { border:0 }
  li span { flex:1; overflow-wrap:anywhere } li.done span { text-decoration:line-through; color:#888 } .empty { padding:18px; color:#888; text-align:center }
  #err { color:var(--bad); margin-top:12px } small { color:#888 }
</style></head>
<body><main>
  <h1>Notes</h1>
  <p class="sub">A Bun web app on App Service, storing notes in Cosmos DB.</p>
  <div id="status"><i></i><span>Connecting to Cosmos DB…</span></div>
  <form id="f"><input id="t" type="text" placeholder="Write a note…" autocomplete="off" required><button>Add</button></form>
  <ul id="list"></ul>
  <div id="err" role="alert"></div>
  <p><small id="meta"></small></p>
</main>
<script>
const $ = (id) => document.getElementById(id)
const api = async (path, opt) => { const r = await fetch(path, opt); const b = r.status === 204 ? null : await r.json(); if (!r.ok) throw new Error(b?.error ?? r.statusText); return b }
const esc = (s) => s.replace(/[&<>"]/g, (c) => ({ '&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;' }[c]))
async function status() {
  try {
    const s = await api('/api/status')
    $('status').className = 'ok'; $('status').lastChild.textContent = 'Cosmos DB connected: ' + s.database + '/' + s.container
    $('meta').textContent = 'Bun ' + s.bun + ' · instance ' + s.instance + ' · ' + s.endpoint
  } catch (e) { $('status').className = 'bad'; $('status').lastChild.textContent = 'Cosmos DB not reachable'; $('err').textContent = e.message }
}
async function load() {
  try {
    const notes = await api('/api/notes'); $('err').textContent = ''
    $('list').innerHTML = notes.length ? notes.map((n) => '<li class="' + (n.done ? 'done' : '') + '"><input type="checkbox" data-id="' + n.id + '" ' + (n.done ? 'checked' : '') + '><span>' + esc(n.text) + '</span><button class="ghost" data-del="' + n.id + '">Delete</button></li>').join('') : '<div class="empty">No notes yet. Add the first one above.</div>'
  } catch (e) { $('err').textContent = e.message }
}
$('f').onsubmit = async (e) => { e.preventDefault(); try { await api('/api/notes', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ text: $('t').value }) }); $('t').value = ''; await load() } catch (x) { $('err').textContent = x.message } }
$('list').onclick = async (e) => { const t = e.target; try { if (t.dataset.del) await api('/api/notes/' + t.dataset.del, { method: 'DELETE' }); else if (t.dataset.id) await api('/api/notes/' + t.dataset.id, { method: 'PATCH' }); await load() } catch (x) { $('err').textContent = x.message } }
status().then(load)
</script></body></html>`
