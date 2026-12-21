import { defineConfig } from 'vitepress'
// The manual's pages in reading order. `scripts/compile-manual.py` reads the
// same file to write the contents page `:help` shows.
import sidebar from './sidebar.json'

// Two channels are deployed: the latest tagged release (served at the site
// root) and nightly (built from the working tree, served under /nightly/).
// CI builds the release channel with the tag's own copy of this directory,
// so its config, sidebar and pages always match, and passes it these env
// vars: renaming one breaks the build of every tag that predates the rename.
// `npm run dev`/`npm run build` with none set builds a single nightly site.
const channel = process.env.DOCS_CHANNEL ?? 'nightly'
const outDir = process.env.DOCS_OUT ?? '.vitepress/dist'
const base = process.env.DOCS_BASE ?? '/HUME/'
const releaseTag = process.env.DOCS_RELEASE_TAG ?? 'latest release'

// The channel you're currently on links internally (base-relative, correct
// in dev and in either deployed build); the other channel has no local
// build to point at, so it always links to the deployed site.
const releaseLink = channel === 'release' ? '/' : 'https://cvlmtg.github.io/HUME/'
const nightlyLink = channel === 'nightly' ? '/' : 'https://cvlmtg.github.io/HUME/nightly/'

export default defineConfig({
  title: 'HUME',
  description: 'User manual for HUME — a modal text editor for the terminal',

  base,
  srcDir: 'docs',
  outDir,
  // light + dark toggle (default). Use 'dark' to default to dark mode.
  appearance: true,

  // Load the theme fonts. (Or self-host them under /public for offline builds.)
  head: [
    // Head hrefs aren't base-rewritten by VitePress like markdown asset
    // paths are, so `base` must be prepended explicitly here.
    ['link', { rel: 'icon', type: 'image/svg+xml', href: `${base}favicon.svg` }],
    ['link', { rel: 'preconnect', href: 'https://fonts.googleapis.com' }],
    ['link', { rel: 'preconnect', href: 'https://fonts.gstatic.com', crossorigin: '' }],
    ['link', {
      rel: 'stylesheet',
      href: 'https://fonts.googleapis.com/css2?family=Newsreader:ital,wght@0,400;0,500;0,600;1,400;1,500&family=IBM+Plex+Mono:wght@400;500;600&family=IBM+Plex+Sans:wght@400;500;600&display=swap',
    }],
  ],

  markdown: {
    // Each space-separated word of inline code is its own <span>, so a table
    // that lets code wrap (theme/sand.css) breaks it only between words, never
    // after a hyphen inside one.
    config(md) {
      md.renderer.rules.code_inline = (tokens, idx, _options, _env, slf) => {
        const token = tokens[idx]
        const words = token.content.split(' ').map((word) => `<span>${md.utils.escapeHtml(word)}</span>`)
        return `<code${slf.renderAttrs(token)}>${words.join(' ')}</code>`
      }
    },
  },

  themeConfig: {
    nav: [
      { text: 'Manual', link: '/' },
      {
        text: channel === 'release' ? releaseTag : 'nightly',
        items: [
          // target: '_self' isn't cosmetic: without it, VitePress's SPA router
          // intercepts the click and resolves the other channel's absolute URL
          // against this build's own base, silently loading the wrong page chunk.
          { text: releaseTag, link: releaseLink, target: '_self', noIcon: true },
          { text: 'nightly', link: nightlyLink, target: '_self', noIcon: true },
        ],
      },
    ],

    sidebar,

    socialLinks: [
      { icon: 'github', link: 'https://github.com/cvlmtg/HUME' },
    ],

    footer: {
      message: 'Released under the MIT License.',
    },

    search: { provider: 'local' },

    // Consumed by theme/Layout.vue to render the nightly banner.
    channel,
    releaseTag,
    releaseLink,
  } satisfies DefaultTheme.Config & {
    channel: string
    releaseTag: string
    releaseLink: string
  },
})
