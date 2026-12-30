// Writes dist/client/sitemap.xml from the pages the build has rendered, with
// the canonical address each of them names.
import { globSync, readFileSync, writeFileSync } from 'node:fs';

const urls = globSync('dist/client/**/index.html')
  .map((file) => {
    const url = readFileSync(file, 'utf8').match(/<link rel="canonical" href="([^"]+)"/)?.[1];
    if (!url) throw new Error(`${file} has no canonical address`);
    return url;
  })
  .sort();

writeFileSync(
  'dist/client/sitemap.xml',
  `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${urls.map((url) => `  <url><loc>${url}</loc></url>`).join('\n')}
</urlset>
`,
);
