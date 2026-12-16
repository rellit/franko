import type { APIRoute } from 'astro';

// robots.txt wird beim Build aus `site` in astro.config.mjs erzeugt, damit der Sitemap-Verweis
// bei einem Domainwechsel nicht von Hand nachgezogen werden muss. Die Sitemap selbst erzeugt
// Starlight (@astrojs/sitemap) aus allen Seiten; scripts/check-sitemap.mjs prüft beides nach dem Build.
export const GET: APIRoute = ({ site }) => {
	if (!site) throw new Error('`site` fehlt in astro.config.mjs – ohne sie entsteht keine Sitemap.');
	const sitemap = new URL('sitemap-index.xml', site);
	return new Response(`User-agent: *\nAllow: /\n\nSitemap: ${sitemap.href}\n`, {
		headers: { 'Content-Type': 'text/plain; charset=utf-8' },
	});
};
