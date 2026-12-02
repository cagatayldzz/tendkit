import {execFileSync} from 'node:child_process'
import {fileURLToPath} from 'node:url'

const repositoryRoot = fileURLToPath(new URL('../../', import.meta.url))
const productName = execFileSync('bash', ['scripts/product.sh', 'name'], {
  cwd: repositoryRoot,
  encoding: 'utf8'
}).trim()
const repositoryUrl = 'https://github.com/cagatayldzz/tendkit'
const architectureUrl = `${repositoryUrl}/blob/main/docs/architecture.md`

export default {
  title: productName,
  tagline: 'A native desktop app for developer tools and disk usage.',
  url: process.env.DOCS_ORIGIN ?? 'https://cagatayldzz.github.io',
  baseUrl: `${(process.env.DOCS_BASE ?? '/').replace(/\/$/, '')}/`,
  onBrokenLinks: 'throw',
  onBrokenAnchors: 'throw',
  markdown: {
    hooks: {onBrokenMarkdownLinks: 'throw'}
  },
  customFields: {
    downloadUrl: `${repositoryUrl}/releases/latest`,
    architectureUrl
  },
  presets: [
    ['classic', {
      docs: {
        path: '.',
        include: ['guide/**/*.md', 'development/**/*.md'],
        routeBasePath: '/',
        sidebarPath: './sidebars.mjs'
      },
      blog: false,
      theme: {customCss: './src/css/theme.css'}
    }]
  ],
  themes: [
    ['@easyops-cn/docusaurus-search-local', {
      hashed: true,
      docsRouteBasePath: '/',
      docsDir: '.',
      indexBlog: false
    }]
  ],
  themeConfig: {
    colorMode: {respectPrefersColorScheme: true},
    navbar: {
      title: productName,
      items: [
        {type: 'docSidebar', sidebarId: 'guide', label: 'Guide'},
        {href: architectureUrl, label: 'Architecture'},
        {type: 'docSidebar', sidebarId: 'development', label: 'Development'},
        {href: `${repositoryUrl}/releases`, label: 'Releases'},
        {href: repositoryUrl, label: 'GitHub', position: 'right'}
      ]
    }
  }
}
