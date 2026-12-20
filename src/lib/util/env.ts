export const env = {
  /**
   * Server URL the "Local / OpenAI-compatible" provider starts with. May be a
   * path on this site (e.g. /aegis/v1) when the proxy in front of the editor
   * forwards it to a gateway. Empty keeps the Ollama default.
   */
  aiBaseUrl: import.meta.env.MERMAID_AI_BASE_URL ?? '',
  /** Model that provider starts with, e.g. a gateway route name. */
  aiModel: import.meta.env.MERMAID_AI_MODEL ?? '',
  /** Base URL of the hosted AI proxy; empty disables the subscription tier. */
  aiProxyUrl: import.meta.env.MERMAID_AI_PROXY_URL ?? '',
  analyticsUrl: import.meta.env.MERMAID_ANALYTICS_URL ?? '',
  docsUrl: import.meta.env.MERMAID_DOCS_URL ?? 'https://mermaid.js.org',
  domain: import.meta.env.MERMAID_DOMAIN ?? '',
  hidePrivacyPolicy: import.meta.env.MERMAID_HIDE_PRIVACY_POLICY === 'true',
  isEnabledMermaidChartLinks: import.meta.env.MERMAID_IS_ENABLED_MERMAID_CHART_LINKS === 'true',
  krokiRendererUrl: import.meta.env.MERMAID_KROKI_RENDERER_URL ?? '',
  privacyPolicyUrl: import.meta.env.MERMAID_PRIVACY_POLICY_URL ?? '',
  rendererUrl: import.meta.env.MERMAID_RENDERER_URL ?? '',
  /**
   * Origin of the Rust backend. Empty means same-origin, which is the
   * case when that server is also serving this frontend; set it only for
   * split deployments where the two are on different hosts.
   */
  serverUrl: import.meta.env.MERMAID_SERVER_URL ?? ''
} as const;
