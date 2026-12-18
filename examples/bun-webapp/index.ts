// Minimal Bun web app for App Service testing. Echoes what App Service gives a container.
const port = Number(process.env.PORT ?? process.env.WEBSITES_PORT ?? 3000)

Bun.serve({
  port,
  fetch(req) {
    const url = new URL(req.url)
    if (url.pathname === '/healthz') return new Response('ok')
    return Response.json({
      app: 'bun-hello',
      bun: Bun.version,
      time: new Date().toISOString(),
      path: url.pathname,
      port,
      // Easy Auth / App Service headers show up here when present
      headers: Object.fromEntries([...req.headers].filter(([k]) => k.startsWith('x-ms-') || k === 'host')),
      env: { WEBSITES_PORT: process.env.WEBSITES_PORT, PORT: process.env.PORT },
    })
  },
})
console.log(`bun-hello listening on :${port}`)
