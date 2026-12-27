/** The rendered documentation, from docs/plugin.ts. */
declare module "virtual:docs" {
  const pages: Record<string, () => Promise<{ default: { title: string; html: string } }>>
  export default pages
}
