// The user documentation: which files in the repo's docs/ are pages, in what order. Pages that
// aren't here (design notes, developing, releasing) are for contributors, and stay on GitHub.

export interface Page {
  /** The page's address under /docs. The first page has none: it is /docs itself. */
  slug: string
  /** The file in docs/. */
  file: string
  /** Its name in the navigation. */
  label: string
}

export const SECTIONS: { title: string; pages: Page[] }[] = [
  {
    title: "Start here",
    pages: [
      { slug: "", file: "guide.md", label: "Getting started" },
      { slug: "verdicts", file: "verdicts.md", label: "Reading verdicts" },
      { slug: "how-it-works", file: "concepts.md", label: "How it works" },
      { slug: "troubleshooting", file: "troubleshooting.md", label: "Troubleshooting" },
    ],
  },
  {
    title: "Using wirewolf",
    pages: [
      { slug: "dashboard", file: "dashboard.md", label: "The dashboard" },
      { slug: "incidents", file: "incidents.md", label: "Incidents and reports" },
      { slug: "speed-tests", file: "speed-tests.md", label: "Speed tests" },
      { slug: "notifications", file: "notifications.md", label: "Notifications" },
      { slug: "ask-ai", file: "ask-ai.md", label: "Ask an AI" },
      { slug: "logs", file: "logs.md", label: "Logs" },
      { slug: "terminal", file: "terminal.md", label: "In the terminal" },
    ],
  },
  {
    title: "Setting up",
    pages: [
      { slug: "install", file: "deploy.md", label: "Installing on a server" },
      { slug: "mac-app", file: "app.md", label: "The Mac app" },
      { slug: "configuration", file: "configuration.md", label: "Configuration" },
      { slug: "sign-in", file: "sign-in.md", label: "Sign-in and access" },
      { slug: "integrations", file: "integrations.md", label: "Integrations" },
    ],
  },
  {
    title: "Reference",
    pages: [
      { slug: "config-file", file: "config.md", label: "Config file" },
      { slug: "cli", file: "cli.md", label: "Command line" },
      { slug: "api", file: "api.md", label: "API" },
    ],
  },
]

export const PAGES: Page[] = SECTIONS.flatMap((s) => s.pages)
