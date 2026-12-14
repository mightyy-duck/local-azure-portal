import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

const target = process.env.PORTAL_API ?? 'http://127.0.0.1:8080'

export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    proxy: { '/api': target, '/subscriptions': target, '/proxy': target },
  },
  build: {
    chunkSizeWarningLimit: 600,
    rollupOptions: {
      output: {
        manualChunks(id: string) {
          if (id.includes('node_modules/@fluentui') || id.includes('node_modules/@griffel')) return 'fluent'
          if (id.includes('node_modules/react-dom') || id.includes('node_modules/react/')) return 'react'
        },
      },
    },
  },
})
