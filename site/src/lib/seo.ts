import { appName, siteUrl } from './shared';

/**
 * The head of one page: its title and description, also for link previews, and
 * its canonical address. GitHub Pages serves every page with a final slash and
 * redirects the address without one. `path` is under the site, such as
 * `/docs/install`.
 */
export function pageHead(page: { title: string; description?: string; path: string }) {
  const url = `${siteUrl}${page.path.replace(/\/$/, '')}/`;
  const { title, description } = page;
  return {
    meta: [
      { title },
      { name: 'description', content: description },
      { property: 'og:type', content: 'website' },
      { property: 'og:site_name', content: appName },
      { property: 'og:title', content: title },
      { property: 'og:description', content: description },
      { property: 'og:url', content: url },
      { property: 'og:image', content: `${siteUrl}/og.png` },
      { property: 'og:image:width', content: '1200' },
      { property: 'og:image:height', content: '630' },
      {
        property: 'og:image:alt',
        content: 'Coris: run agents in parallel, review what they changed, merge it.',
      },
      { name: 'twitter:card', content: 'summary_large_image' },
    ],
    links: [{ rel: 'canonical', href: url }],
  };
}
