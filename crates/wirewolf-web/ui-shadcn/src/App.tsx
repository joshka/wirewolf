import { lazy, Suspense, useEffect, useMemo } from "react"
import { Activity, BookOpen, ChartLine, Flag, Gauge, ScrollText, Settings, type LucideIcon } from "lucide-react"
import { ThemeProvider, useTheme } from "next-themes"
import { Badge } from "@/components/ui/badge"
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarInset,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarProvider,
  SidebarTrigger,
  useSidebar,
} from "@/components/ui/sidebar"
import { Toaster } from "@/components/ui/sonner"
import { TooltipProvider } from "@/components/ui/tooltip"
import { hopIcon } from "@/components/path"
import { HelpLink } from "@/components/help"
import { StatusIcon } from "@/components/status"
import { HELP } from "@/lib/help"
import { statusLabel } from "@/lib/format"
import { AccountControl, LiveIndicator, ScenarioSwitcher, ThemeToggle } from "@/components/chrome"
import { loadSession, signIn, useSession } from "@/lib/session"
import { Button } from "@/components/ui/button"
import { start, useLive } from "@/lib/live"
import { BASE, href, navigate, onLinkClick, useRoute, type Route } from "@/lib/router"
import { connectDesktop, isDesktop, isHelpWindow, syncDesktopTheme } from "@/lib/desktop"
import { NowView } from "@/views/now"
import { findHop, targetHop } from "@/lib/targets"
import type { Hop } from "@/lib/api"

// Every page but Now loads on first visit, which keeps the chart library and the settings
// editor off the critical path.
const HistoryView = lazy(() => import("@/views/history").then((m) => ({ default: m.HistoryView })))
const IncidentsView = lazy(() => import("@/views/incidents").then((m) => ({ default: m.IncidentsView })))
const IncidentView = lazy(() => import("@/views/incidents").then((m) => ({ default: m.IncidentView })))
const SpeedView = lazy(() => import("@/views/speed").then((m) => ({ default: m.SpeedView })))
const SettingsView = lazy(() => import("@/views/settings").then((m) => ({ default: m.SettingsView })))
const LogsView = lazy(() => import("@/views/logs").then((m) => ({ default: m.LogsView })))
const ReportView = lazy(() => import("@/views/report").then((m) => ({ default: m.ReportView })))
const DocsView = lazy(() => import("@/views/docs").then((m) => ({ default: m.DocsView })))
const HopView = lazy(() => import("@/views/hop").then((m) => ({ default: m.HopView })))

const NAV: { route: Route; label: string; icon: LucideIcon }[] = [
  { route: { name: "now" }, label: "Now", icon: Activity },
  { route: { name: "history" }, label: "History", icon: ChartLine },
  { route: { name: "incidents" }, label: "Incidents", icon: Flag },
  { route: { name: "speed" }, label: "Speed", icon: Gauge },
  { route: { name: "logs" }, label: "Logs", icon: ScrollText },
  { route: { name: "settings" }, label: "Settings", icon: Settings },
  { route: { name: "docs" }, label: "Docs", icon: BookOpen },
]

const isActive = (nav: Route, cur: Route) =>
  nav.name === cur.name || (nav.name === "incidents" && (cur.name === "incident" || (cur.name === "hop" && !!cur.incident)))

/** The desktop app's help window: the docs without the dashboard around them. */
function HelpWindow() {
  const route = useRoute()
  return (
    <ThemeProvider attribute="class" defaultTheme="system" enableSystem disableTransitionOnChange>
      <main className="p-4">
        <Suspense fallback={null}>
          <DocsView slug={(route.name === "docs" && route.page) || ""} />
        </Suspense>
      </main>
    </ThemeProvider>
  )
}

export default function App() {
  return isHelpWindow ? <HelpWindow /> : <Dashboard />
}

function Dashboard() {
  useEffect(() => {
    loadSession()
    start()
  }, [])
  return (
    <ThemeProvider attribute="class" defaultTheme="system" enableSystem disableTransitionOnChange>
      <TooltipProvider delay={300}>
        <SidebarProvider defaultOpen={initialSidebarOpen()}>
          <a
            href="#main"
            className="sr-only z-50 rounded-md bg-background text-sm font-medium focus:not-sr-only focus:fixed focus:px-3 focus:py-2 focus:top-2 focus:left-2 focus:ring-2 focus:ring-ring"
          >
            Skip to content
          </a>
          <AppSidebar />
          <Main />
          {isDesktop && <DesktopBridge />}
        </SidebarProvider>
        <Toaster position="top-center" />
      </TooltipProvider>
    </ThemeProvider>
  )
}

/**
 * The sidebar's last state if the user toggled it (the sidebar saves it in a cookie), otherwise
 * open only on wide screens: on a tablet the full sidebar leaves the page too narrow, so it
 * starts collapsed to icons.
 */
function initialSidebarOpen(): boolean {
  const saved = document.cookie.match(/(?:^|; )sidebar_state=(true|false)/)?.[1]
  return saved ? saved === "true" : window.innerWidth >= 1024
}

/**
 * Inside the desktop app: runs the menu bar's commands (View → History, Toggle Sidebar, …) and
 * tells the window which theme the dashboard shows.
 */
function DesktopBridge() {
  const { toggleSidebar } = useSidebar()
  const { theme } = useTheme()
  useEffect(() => {
    let stop: (() => void) | undefined
    let gone = false
    connectDesktop({ navigate, toggleSidebar }).then((s) => (gone ? s() : (stop = s)))
    return () => {
      gone = true
      stop?.()
    }
  }, [toggleSidebar])
  useEffect(() => {
    syncDesktopTheme(theme).catch(() => {})
  }, [theme])
  return null
}

/**
 * The desktop app hides the title bar, so the traffic lights sit over the page's top edge. This
 * keeps that strip clear, and makes it (and empty sidebar space) drag the window, as a Mac app's
 * toolbar and sidebar do.
 */
const dragRegion = isDesktop ? { "data-tauri-drag-region": true } : {}

function AppSidebar() {
  const route = useRoute()
  const meta = useLive((s) => s.meta)
  const open = useLive((s) => s.incidents.filter((i) => !i.ended).length)
  const hops = useLive((s) => s.snapshot?.hops)
  const rawTargets = useLive((s) => s.snapshot?.targets)
  const targets = useMemo(() => rawTargets?.map(targetHop), [rawTargets])
  const { setOpenMobile } = useSidebar()
  const go = (e: React.MouseEvent<HTMLAnchorElement>) => {
    onLinkClick(e)
    setOpenMobile(false)
  }
  return (
    <Sidebar collapsible="icon">
      {isDesktop && <div {...dragRegion} className="h-7 shrink-0" />}
      <SidebarHeader className="gap-3 p-4 group-data-[collapsible=icon]:p-2">
        <div className="flex items-center gap-2 group-data-[collapsible=icon]:flex-col">
          <a
            href={href({ name: "now" })}
            onClick={go}
            aria-label="wirewolf home"
            className="flex min-w-0 flex-1 items-center gap-2 rounded-md outline-none focus-visible:ring-2 focus-visible:ring-sidebar-ring group-data-[collapsible=icon]:flex-none"
          >
            <svg viewBox="0 0 32 32" fill="currentColor" aria-hidden="true" className="size-8 shrink-0 text-violet-500 group-data-[collapsible=icon]:size-6">
              <path fillRule="evenodd" d="M4 3 12 9H20L28 3 26 13H30L27 22 16 30 5 22 2 13H6ZM8 14 10 19 14 17ZM24 14 18 17 22 19Z" />
            </svg>
            <span className="truncate text-xl font-semibold tracking-tight group-data-[collapsible=icon]:hidden">wirewolf</span>
          </a>
          <div className="flex items-center gap-0.5 group-data-[collapsible=icon]:flex-col">
            <ThemeToggle />
            <SidebarTrigger aria-label="Toggle navigation" className="hidden md:inline-flex" />
          </div>
        </div>
        <div className="flex min-w-0 items-center gap-2 group-data-[collapsible=icon]:hidden">
          <LiveIndicator />
          {meta && <span className="min-w-8 truncate font-mono text-[11px] text-muted-foreground" title={meta.host}>{meta.host}</span>}
          <div className="ml-auto flex min-w-0 justify-end">
            <AccountControl />
          </div>
        </div>
      </SidebarHeader>
      <SidebarContent {...dragRegion}>
        <nav aria-label="Primary" className="contents">
          <SidebarGroup>
            <SidebarMenu>
              {NAV.map((n) => (
                <SidebarMenuItem key={n.label}>
                  <SidebarMenuButton
                    isActive={isActive(n.route, route)}
                    tooltip={n.label}
                    render={<a href={href(n.route)} onClick={go} aria-current={isActive(n.route, route) ? "page" : undefined} />}
                  >
                    <n.icon aria-hidden />
                    <span>{n.label}</span>
                    {n.route.name === "incidents" && open > 0 && (
                      <Badge variant="count" className="ml-auto" aria-label={`${open} open`}>
                        {open}
                      </Badge>
                    )}
                  </SidebarMenuButton>
                </SidebarMenuItem>
              ))}
            </SidebarMenu>
          </SidebarGroup>
          {[["Path", hops], ["Targets", targets]].map(([label, list]) =>
            list && list.length > 0 ? (
              <SidebarGroup key={label as string}>
                <SidebarGroupLabel>{label as string}</SidebarGroupLabel>
                <SidebarMenu>
                  {(list as Hop[]).map((h) => {
                    const active = route.name === "hop" && !route.incident && route.id === h.id
                    const Icon = hopIcon[h.kind]
                    return (
                      <SidebarMenuItem key={h.id}>
                        <SidebarMenuButton
                          isActive={active}
                          tooltip={h.label}
                          render={
                            <a
                              href={href({ name: "hop", id: h.id })}
                              onClick={go}
                              aria-current={active ? "page" : undefined}
                              aria-label={`${h.label}: ${statusLabel[h.status]}`}
                            />
                          }
                        >
                          <Icon aria-hidden />
                          <span>{h.label}</span>
                          <StatusIcon status={h.status} className="ml-auto group-data-[collapsible=icon]:hidden" />
                        </SidebarMenuButton>
                      </SidebarMenuItem>
                    )
                  })}
                </SidebarMenu>
              </SidebarGroup>
            ) : null,
          )}
        </nav>
      </SidebarContent>
      <SidebarFooter className="items-start gap-2 px-4 pb-4 group-data-[collapsible=icon]:hidden">
        <ScenarioSwitcher />
        {meta && (
          <span className="text-xs text-muted-foreground">wirewolf v{meta.version}</span>
        )}
        {/* Only the website's demo is served from a subpath; its home page is at the root. */}
        {BASE && (
          <a href="/" className="text-xs text-muted-foreground underline underline-offset-4 hover:text-foreground">
            About wirewolf
          </a>
        )}
      </SidebarFooter>
    </Sidebar>
  )
}

function Main() {
  const route = useRoute()
  const severity = useLive((s) => s.snapshot?.verdict.severity)
  const error = useLive((s) => s.error)
  const session = useSession()
  const locked = !!session?.reads_require_login && !session.user
  const snapshotHop = useLive((s) => (route.name === "hop" ? findHop(s.snapshot, route.id)?.label : undefined))
  const title = route.name === "incident" ? "Incident" : route.name === "report" ? "Connection report" : route.name === "hop" ? (snapshotHop ?? route.id) : (NAV.find((n) => isActive(n.route, route))?.label ?? "wirewolf")
  const docs = route.name === "docs"
  useEffect(() => {
    const sev = severity && severity !== "healthy" ? `⚠ ${severity} · ` : ""
    if (docs) return // The docs page sets its own.
    document.title = `${sev}${title} · wirewolf`
  }, [title, severity, docs])
  return (
    <SidebarInset>
      {isDesktop && <div {...dragRegion} className="sticky top-0 z-30 h-7 shrink-0 bg-background" />}
      {/* Phones only: the sidebar is a sheet there, so it needs a trigger. */}
      <header className="sticky top-0 z-30 flex h-12 items-center gap-2 border-b bg-background/80 px-3 backdrop-blur md:hidden">
        <SidebarTrigger aria-label="Open navigation" />
        <span className="font-semibold">wirewolf</span>
        <div className="ml-auto flex items-center gap-2">
          <AccountControl />
          <LiveIndicator />
        </div>
      </header>
      <main id="main" tabIndex={-1} className="mx-auto w-full max-w-7xl flex-1 p-4 outline-none sm:p-6">
        {route.name === "docs" ? (
          // Readable without signing in: it has nothing about this network, and may explain the sign-in.
          <Suspense fallback={null}>
            <DocsView slug={route.page ?? ""} />
          </Suspense>
        ) : locked ? (
          <div className="mx-auto mt-24 max-w-sm space-y-3 text-center">
            <h1 className="text-xl font-semibold">Sign in to see this network</h1>
            <p className="text-sm text-muted-foreground">This wirewolf only shows its dashboard to signed-in users.</p>
            {session.login_url ? (
              <Button onClick={() => signIn(session.login_url!)}>Sign in</Button>
            ) : (
              <p className="text-sm text-muted-foreground">Sign in through the proxy in front of wirewolf.</p>
            )}
            <p className="text-sm">
              <HelpLink to={HELP.signIn}>Help with signing in</HelpLink>
            </p>
          </div>
        ) : (
          <>
            {error && <p className="mb-4 rounded-lg border border-fail/30 bg-fail/10 p-3 text-sm text-fail">{error}</p>}
            <Suspense fallback={null}>
              {route.name === "now" && <NowView />}
              {route.name === "history" && <HistoryView query={route.query} />}
              {route.name === "incidents" && <IncidentsView />}
              {route.name === "incident" && <IncidentView id={route.id} />}
              {route.name === "speed" && <SpeedView />}
              {route.name === "settings" && <SettingsView />}
              {route.name === "logs" && <LogsView tab={route.tab ?? "activity"} />}
              {route.name === "report" && <ReportView />}
              {route.name === "hop" && <HopView key={`${route.incident}/${route.id}`} id={route.id} incident={route.incident} />}
            </Suspense>
          </>
        )}
      </main>
    </SidebarInset>
  )
}
