import { defineConfig, passthroughImageService } from 'astro/config';
import starlight from '@astrojs/starlight';

const docsBase = process.env.DOCS_BASE ?? '/owly-backend';

export default defineConfig({
  site: 'https://averyfreeman.github.io',
  base: docsBase,
  image: {
    service: passthroughImageService(),
  },
  integrations: [
    starlight({
      title: 'Owly Backend',
      description:
        'Local-first autonomous AI assistant runtime, headless HTTP/WebSocket/SSE gateway, and CLI written in Rust.',
      logo: {
        src: './src/assets/owly-mascot.png',
        alt: 'Owly mascot',
      },
      favicon: '/favicon.ico',
      head: [
        { tag: 'meta', attrs: { name: 'theme-color', content: '#1E3A5F' } },
      ],
      customCss: [
        'asciinema-player/dist/bundle/asciinema-player.css',
        './src/styles/custom.css',
      ],
      social: [
        {
          icon: 'github',
          label: 'GitHub',
          href: 'https://github.com/averyfreeman/owly-backend',
        },
      ],
      sidebar: [
        {
          label: 'Guides',
          items: [
            { label: 'Getting Started', slug: 'guides/getting-started' },
            { label: 'Deployment & Docker', slug: 'guides/deployment' },
            { label: 'Owly Ecosystem', slug: 'guides/ecosystem' },
          ],
        },
        {
          label: 'Architecture',
          items: [
            { label: 'Component Blueprint', slug: 'architecture/blueprint' },
            { label: 'Extension Traits', slug: 'architecture/traits' },
          ],
        },
        {
          label: 'Reference',
          items: [
            { label: 'Command Reference & Demos', slug: 'reference/commands' },
            { label: 'Gateway & OpenAPI', slug: 'reference/openapi' },
            { label: 'Rust Crates & Traits', slug: 'reference/crates-and-traits' },
            { label: 'Unix Man Pages', slug: 'reference/man-pages' },
          ],
        },
      ],
    }),
  ],
});
