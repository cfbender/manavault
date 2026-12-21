import { Link, Outlet, useLocation } from "@tanstack/react-router"
import {
  ArrowLeftRight,
  Boxes,
  Home,
  Layers,
  Menu,
  Monitor,
  Moon,
  ScanLine,
  Search,
  Settings,
  Sun,
} from "lucide-react"
import { useEffect, useState, type ReactNode } from "react"
import { isolatedDocumentNavigation } from "../lib/cross-origin-isolation"
import { PageTitleProvider, usePageTitleValue } from "../lib/page-title"
import { useTheme } from "../lib/theme"
import { cn } from "../lib/utils"
import { Button } from "./ui/button"
import { Popover, PopoverContent, PopoverTrigger } from "./ui/popover"
import { ToggleGroup, ToggleGroupItem } from "./ui/toggle-group"
import { CardSizeSlider } from "./card-size-slider"

const navItems = [
  { to: "/" as const, label: "Home", icon: Home },
  { to: "/cards" as const, label: "Cards", icon: Search },
  { to: "/collection" as const, label: "Collection", icon: Boxes },
  { to: "/scan" as const, label: "Scan", icon: ScanLine },
  { to: "/decks" as const, label: "Decks", icon: Layers },
  { to: "/trade" as const, label: "Trade", icon: ArrowLeftRight },
  { to: "/settings" as const, label: "Settings", icon: Settings },
]

function navItemActive(pathname: string, to: (typeof navItems)[number]["to"]) {
  return pathname === to || (to !== "/" && pathname.startsWith(`${to}/`))
}

function ThemeToggle({ onSelect }: { onSelect?: () => void }) {
  const { theme, setTheme } = useTheme()
  const options = [
    { value: "system" as const, label: "System", icon: Monitor },
    { value: "light" as const, label: "Light", icon: Sun },
    { value: "dark" as const, label: "Dark", icon: Moon },
  ]

  return (
    <ToggleGroup
      type="single"
      value={theme}
      aria-label="Theme"
      onValueChange={(value) => {
        if (!value) return
        setTheme(value as typeof theme)
        onSelect?.()
      }}
      className="relative grid h-11 w-36 grid-cols-3 rounded-full border border-base-300 bg-base-200 p-1 shadow-sm"
    >
      <span
        aria-hidden="true"
        className={cn(
          "absolute inset-y-1 left-1 w-[calc((100%-0.5rem)/3)] rounded-full bg-primary/15 ring-1 ring-primary/25 transition-transform",
          theme === "system" && "translate-x-0",
          theme === "light" && "translate-x-full",
          theme === "dark" && "translate-x-[200%]",
        )}
      />
      {options.map((option) => (
        <ToggleGroupItem
          key={option.value}
          value={option.value}
          className={cn(
            "relative z-10 flex h-full w-full items-center justify-center rounded-full transition-colors hover:text-primary focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/35",
            theme === option.value ? "text-primary" : "text-base-content/70",
          )}
          title={option.label}
          aria-label={option.label}
        >
          <option.icon className="h-4 w-4" />
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  )
}

export function AppShell() {
  const { pathname } = useLocation()
  const isShareRoute = pathname.startsWith("/share/")
  const isHomeRoute = pathname === "/"
  const isPlaytestRoute = pathname.includes("/playtest")
  // The scanner is a full-screen camera view with its own chrome.
  const isScanRoute = pathname === "/scan"
  const isCardRoute =
    !isPlaytestRoute &&
    (pathname === "/cards" ||
      pathname.startsWith("/cards/") ||
      pathname === "/collection" ||
      pathname.startsWith("/collection/") ||
      pathname === "/trade" ||
      pathname.startsWith("/trade/") ||
      /^\/decks\/[^/]+$/.test(pathname))
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false)

  useEffect(() => {
    setMobileMenuOpen(false)
  }, [pathname])

  return (
    <PageTitleProvider>
      <div className="app-shell-root min-h-screen bg-base-100 text-base-content">
        <header
          className={cn(
            "app-shell-header sticky top-0 z-30",
            isHomeRoute ? "bg-transparent" : "bg-base-100/95 backdrop-blur",
            (isShareRoute || isPlaytestRoute || isScanRoute) && "hidden",
          )}
        >
          <div className="navbar min-h-16 gap-3 px-0">
            <HeaderBrand />

            <nav className="app-header-nav ml-auto min-w-0 items-center gap-1">
              {navItems.map((item) => (
                <Link
                  key={item.to}
                  to={item.to}
                  reloadDocument={isolatedDocumentNavigation(pathname, item.to)}
                  className={cn(
                    "whitespace-nowrap rounded-full px-3.5 py-2 text-sm font-bold leading-5 transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50",
                    navItemActive(pathname, item.to)
                      ? "bg-primary text-primary-content dark:bg-[color-mix(in_oklch,var(--color-primary),var(--color-base-100)_22%)]"
                      : "text-base-content hover:text-primary",
                  )}
                >
                  {item.label}
                </Link>
              ))}
            </nav>

            <div className="app-header-theme ml-2 shrink-0">
              <ThemeToggle />
            </div>

            <div className="app-header-mobile ml-auto shrink-0">
              <Popover open={mobileMenuOpen} onOpenChange={setMobileMenuOpen}>
                <PopoverTrigger asChild>
                  <button
                    className="btn btn-ghost btn-square h-11 min-h-11 w-11"
                    type="button"
                    aria-label={mobileMenuOpen ? "Close navigation" : "Open navigation"}
                  >
                    <Menu className="h-8 w-8" />
                  </button>
                </PopoverTrigger>
                <PopoverContent align="end" sideOffset={12} className="w-64 p-3">
                  <nav className="grid gap-1" aria-label="Site">
                    {navItems.map((item) => (
                      <Link
                        key={item.to}
                        to={item.to}
                        reloadDocument={isolatedDocumentNavigation(pathname, item.to)}
                        activeOptions={{ exact: item.to === "/" }}
                        activeProps={{ className: "bg-base-200 text-primary" }}
                        className="btn btn-ghost justify-start"
                        onClick={() => setMobileMenuOpen(false)}
                      >
                        <item.icon className="h-4 w-4" />
                        {item.label}
                      </Link>
                    ))}
                  </nav>
                  <div className="mt-3 flex items-center justify-between gap-3 border-t border-base-300 pt-3">
                    <Button
                      data-pwa-install
                      className="hidden"
                      size="sm"
                      onClick={() => setMobileMenuOpen(false)}
                    >
                      <span data-pwa-install-label>Install</span>
                    </Button>
                    <ThemeToggle onSelect={() => setMobileMenuOpen(false)} />
                  </div>
                </PopoverContent>
              </Popover>
            </div>
          </div>
        </header>

        <main
          className={cn(
            "app-shell-main overflow-y-auto",
            isShareRoute && "min-h-screen",
            isPlaytestRoute && "app-shell-main--full overflow-hidden",
          )}
        >
          <div
            className={cn(
              // 105rem up to ~2100px wide, then grow with the screen (keeping
              // ~13.5rem of margin per side) so ultrawides fill with content.
              "mx-auto w-full max-w-[clamp(105rem,100%_-_27rem,240rem)] py-8 sm:py-12 lg:py-16",
              isShareRoute && "px-4",
              isPlaytestRoute && "h-full max-w-none p-0 sm:p-0 lg:p-0",
            )}
          >
            <Outlet />
          </div>
        </main>
        {isCardRoute ? <CardSizeSlider /> : null}
      </div>
    </PageTitleProvider>
  )
}

/**
 * The logo and wordmark. Once the page's heading scrolls up under the header,
 * the page title takes the wordmark's place, so the page stays named.
 */
function HeaderBrand() {
  const { pathname } = useLocation()
  const title = usePageTitleValue()
  const headingAway = useHeadingScrolledAway(pathname)
  const showTitle = Boolean(headingAway && title)

  return (
    <div
      className="app-header-brand relative flex shrink-0 items-center"
      data-show-title={showTitle || undefined}
    >
      <Link
        to="/"
        className="flex min-h-11 min-w-11 items-center gap-3 text-2xl font-black tracking-normal"
      >
        <img src="/images/logo.png" alt="" className="h-7 w-7 shrink-0" />
        <span className="app-header-brand__wordmark hidden truncate sm:inline">ManaVault</span>
      </Link>
      <span
        className="app-header-brand__title pointer-events-none absolute left-10 max-w-[min(28rem,60vw)] truncate whitespace-nowrap text-xl font-black tracking-normal sm:text-2xl"
        aria-hidden="true"
        title={title || undefined}
      >
        {title}
      </span>
    </div>
  )
}

/** Whether the page's main heading has scrolled up out of the scroll area. */
function useHeadingScrolledAway(pathname: string) {
  const [away, setAway] = useState(false)

  useEffect(() => {
    setAway(false)
    const main = document.querySelector<HTMLElement>(".app-shell-main")
    if (!main) return

    let observer: IntersectionObserver | null = null
    const watch = () => {
      const heading = main.querySelector("h1, [data-page-heading]")
      if (!heading) return false
      observer = new IntersectionObserver(
        ([entry]) => {
          const top = entry.rootBounds?.top ?? 0
          setAway(!entry.isIntersecting && entry.boundingClientRect.top < top)
        },
        { root: main },
      )
      observer.observe(heading)
      return true
    }

    if (watch()) return () => observer?.disconnect()
    // The heading may render after data loads.
    const mutations = new MutationObserver(() => {
      if (watch()) mutations.disconnect()
    })
    mutations.observe(main, { childList: true, subtree: true })
    return () => {
      mutations.disconnect()
      observer?.disconnect()
    }
  }, [pathname])

  return away
}

export function PageHeader({
  title,
  bottomActions,
  description,
  actions,
  eyebrow,
}: {
  title: string
  bottomActions?: ReactNode
  description?: string
  actions?: ReactNode
  eyebrow?: string
}) {
  return (
    <section className="card relative mb-7 border border-base-300 bg-base-200">
      <div className="card-body gap-5 p-6 sm:p-8">
        <div className="flex flex-col gap-5 sm:flex-row sm:items-start sm:justify-between">
          <div className="min-w-0 flex-1">
            {eyebrow ? (
              <div className="badge badge-primary badge-outline mb-4 uppercase">{eyebrow}</div>
            ) : null}
            <h1 className="text-4xl font-black tracking-normal sm:text-5xl">{title}</h1>
            {description ? (
              <p className="mt-4 max-w-4xl text-lg text-base-content/70">{description}</p>
            ) : null}
            {bottomActions ? (
              <div className="mt-5 flex flex-wrap items-center justify-end gap-2">
                {bottomActions}
              </div>
            ) : null}
          </div>
          {actions ? (
            <div className="flex shrink-0 flex-wrap items-center gap-2">{actions}</div>
          ) : null}
        </div>
      </div>
    </section>
  )
}

export function PageSection({
  title,
  count,
  children,
}: {
  title?: string
  count?: ReactNode
  children: ReactNode
}) {
  return (
    <section className="space-y-3">
      {title || count ? (
        <div className="flex items-center justify-between gap-3">
          {title ? <h2 className="text-2xl font-black tracking-normal">{title}</h2> : <span />}
          {count ? (
            <span className="badge border-transparent bg-base-200 text-sm">{count}</span>
          ) : null}
        </div>
      ) : null}
      {children}
    </section>
  )
}

export function ActionCard({
  to,
  icon,
  badge,
  badgeTone = "primary",
  title,
  description,
}: {
  to: string
  icon: ReactNode
  badge: ReactNode
  badgeTone?: "primary" | "secondary" | "accent"
  title: string
  description: string
}) {
  const badgeClass = {
    primary: "badge-primary",
    secondary: "badge-secondary",
    accent: "badge-accent",
  }[badgeTone]

  return (
    <Link
      to={to}
      className="card group h-full border border-base-300 bg-base-100 shadow-sm transition-[transform,border-color,box-shadow] hover:-translate-y-1 hover:border-primary/40 hover:shadow-xl focus-visible:border-primary focus-visible:outline-solid focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
    >
      <div className="card-body min-h-64 justify-between p-6">
        <div className="flex items-start justify-between gap-4">
          <div className="text-5xl leading-none">{icon}</div>
          <span className={cn("badge badge-lg badge-outline", badgeClass)}>{badge}</span>
        </div>
        <div>
          <h2 className="text-3xl font-black tracking-normal">{title}</h2>
          <p className="mt-3 text-lg leading-8 text-base-content/70">{description}</p>
        </div>
      </div>
    </Link>
  )
}

export function EmptyPanel({ title, description }: { title: string; description?: string }) {
  return (
    <div className="rounded-box border border-base-300 bg-base-100 p-8 text-center">
      <div className="min-w-0">
        <h2 className="text-xl font-black">{title}</h2>
        {description ? <p className="mt-2 text-base-content/70">{description}</p> : null}
      </div>
    </div>
  )
}
