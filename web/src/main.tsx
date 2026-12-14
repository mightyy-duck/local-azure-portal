import './index.css'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { FluentProvider } from '@fluentui/react-components'
import { RouterProvider } from '@tanstack/react-router'
import { router } from './router'
import { useTheme } from './theme'
import { connectEvents } from './events'

const qc = new QueryClient({ defaultOptions: { queries: { staleTime: 5_000, retry: 1, refetchOnWindowFocus: true } } })
connectEvents(qc)

function Root() {
  const { theme } = useTheme()
  return (
    <FluentProvider theme={theme} style={{ minHeight: '100vh' }}>
      <QueryClientProvider client={qc}>
        <RouterProvider router={router} />
      </QueryClientProvider>
    </FluentProvider>
  )
}

createRoot(document.getElementById('root')!).render(<StrictMode><Root /></StrictMode>)
