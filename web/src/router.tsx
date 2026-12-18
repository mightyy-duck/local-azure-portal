import { createRootRoute, createRoute, createRouter, lazyRouteComponent } from '@tanstack/react-router'
import { Shell } from './Shell'

const root = createRootRoute({ component: Shell })

const home = createRoute({ getParentRoute: () => root, path: '/', component: lazyRouteComponent(() => import('./pages/Home'), 'Home') })
const create = createRoute({ getParentRoute: () => root, path: '/create', validateSearch: (s: Record<string, unknown>) => ({ rg: typeof s.rg === 'string' ? s.rg : '' }), component: lazyRouteComponent(() => import('./pages/Marketplace'), 'Marketplace') })
const wizard = createRoute({ getParentRoute: () => root, path: '/create/$ns/$rtype', validateSearch: (s: Record<string, unknown>) => ({ rg: typeof s.rg === 'string' ? s.rg : '', kind: typeof s.kind === 'string' ? s.kind : '' }), component: lazyRouteComponent(() => import('./pages/CreateWizard'), 'CreateWizard') })
const resources = createRoute({
  getParentRoute: () => root, path: '/resources',
  validateSearch: (s: Record<string, unknown>) => ({ q: typeof s.q === 'string' ? s.q : '' }),
  component: lazyRouteComponent(() => import('./pages/AllResources'), 'AllResources'),
})
const groups = createRoute({ getParentRoute: () => root, path: '/groups', component: lazyRouteComponent(() => import('./pages/Groups'), 'Groups') })
const groupPage = createRoute({ getParentRoute: () => root, path: '/group/$rg', component: lazyRouteComponent(() => import('./pages/ResourceGroup'), 'ResourceGroup') })
const service = createRoute({ getParentRoute: () => root, path: '/service/$ns/$rtype', validateSearch: (s: Record<string, unknown>) => ({ kind: typeof s.kind === 'string' ? s.kind : '' }), component: lazyRouteComponent(() => import('./pages/ServicePage'), 'ServicePage') })
const activity = createRoute({ getParentRoute: () => root, path: '/activity', component: lazyRouteComponent(() => import('./pages/Activity'), 'Activity') })
const environment = createRoute({ getParentRoute: () => root, path: '/environment', component: lazyRouteComponent(() => import('./pages/Environment'), 'Environment') })
const resource = createRoute({
  getParentRoute: () => root, path: '/resource/$rg/$ns/$rtype/$name',
  validateSearch: (s: Record<string, unknown>) => ({ blade: typeof s.blade === 'string' ? s.blade : 'overview' }),
  component: lazyRouteComponent(() => import('./pages/ResourceBlade'), 'ResourceBlade'),
})

const traffic = createRoute({ getParentRoute: () => root, path: '/traffic', component: lazyRouteComponent(() => import('./pages/Traffic'), 'Traffic') })
const appRegs = createRoute({ getParentRoute: () => root, path: '/app-registrations', component: lazyRouteComponent(() => import('./pages/AppRegistrations'), 'AppRegistrations') })
const appReg = createRoute({ getParentRoute: () => root, path: '/app-registrations/$appId', validateSearch: (s: Record<string, unknown>) => ({ blade: typeof s.blade === 'string' ? s.blade : 'overview' }), component: lazyRouteComponent(() => import('./pages/AppRegistrationDetail'), 'AppRegistrationDetail') })
const tree = root.addChildren([appReg, appRegs, traffic, home, create, wizard, resources, groups, groupPage, service, activity, environment, resource])
export const router = createRouter({ routeTree: tree, defaultPreload: 'intent' })
declare module '@tanstack/react-router' { interface Register { router: typeof router } }
