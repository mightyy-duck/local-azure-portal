import { Activity, Archive, Bell, Cable, CalendarClock, Fingerprint, Gauge, Globe, HeartPulse, Layers, Lightbulb, Lock, Network, Server, Tag, Terminal, Wrench, Boxes, Braces, CircleDot, Code, Compass, Database, FileCode, FileJson, FileText, KeyRound, LayoutDashboard, LifeBuoy, ListChecks, Paintbrush, Plug, Rocket, ScrollText, Settings, Share2, ShieldCheck, Sparkles, Stethoscope, Tags, Upload, UserCheck, UserCog, Users, Zap, type LucideIcon } from 'lucide-react'

/** One lucide icon per sidebar entry (resource blades and app registration pages), so menus are scannable. */
export const MENU_ICONS: Record<string, LucideIcon> = {
  // resource blades
  overview: LayoutDashboard, connection: Plug, activity: ScrollText, logs: FileText, iam: Users, quickstart: Rocket,
  repos: Boxes, msexplorer: Database, explorer: Compass, query: Code, sas: KeyRound, deployment: Upload, auth: ShieldCheck,
  functions: Zap, code: FileCode, config: Settings,
  // app registration pages
  slots: Layers, envvars: Braces, instances: Server, identity: Fingerprint, backups: Archive, domains: Globe, certificates: ShieldCheck,
  networking: Network, webjobs: CalendarClock, connector: Cable, locks: Lock, perf: Gauge, plan: Server, scaleout: Layers, devtools: Terminal,
  ssh: Terminal, apim: Cable, cors: Globe, alerts: Bell, metrics: Activity, health: HeartPulse, appinsights: Lightbulb, diag: Wrench,
  applogs: FileText, logstream: ScrollText, tasks: CalendarClock, export: FileJson, health2: HeartPulse, tags: Tag,
  integration: Sparkles, diagnose: Stethoscope, branding: Paintbrush, authentication: ShieldCheck, secrets: KeyRound, token: Braces,
  permissions: ListChecks, expose: Share2, roles: Tags, owners: UserCog, rolesadmin: UserCheck, users: Users, manifest: FileJson, support: LifeBuoy,
}
export function MenuIcon({ k, size = 16 }: { k: string; size?: number }) {
  const I = MENU_ICONS[k] ?? CircleDot
  return <I size={size} aria-hidden style={{ flexShrink: 0 }} />
}
