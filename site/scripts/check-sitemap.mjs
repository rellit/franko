// Prüft nach `astro build`, dass robots.txt auf die Sitemap zeigt und die Sitemap genau die
// gebauten Seiten enthält. Läuft als Teil von `npm run build`, also lokal und im Pages-Workflow.
// Seiten mit <meta name="robots" content="noindex"> dürfen fehlen.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const dist = fileURLToPath(new URL('../dist/', import.meta.url));
const errors = [];

const read = (file) => readFileSync(join(dist, file), 'utf8');
const locs = (xml) => [...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((m) => m[1].trim());
const localFile = (url) => decodeURIComponent(new URL(url).pathname).replace(/^\//, '');

// robots.txt → Sitemap-Index
if (!existsSync(join(dist, 'robots.txt'))) {
	console.error('check-sitemap: dist/robots.txt fehlt (src/pages/robots.txt.ts).');
	process.exit(1);
}
const indexUrl = read('robots.txt').match(/^Sitemap:\s*(\S+)\s*$/m)?.[1];
if (!indexUrl) {
	console.error('check-sitemap: robots.txt enthält keine Zeile „Sitemap: …“.');
	process.exit(1);
}
const origin = new URL(indexUrl).origin;
if (!existsSync(join(dist, localFile(indexUrl)))) {
	console.error(`check-sitemap: ${indexUrl} wurde nicht gebaut – ist \`site\` in astro.config.mjs gesetzt?`);
	process.exit(1);
}

// Sitemap-Index → alle URLs
const listed = new Set();
for (const sitemapUrl of locs(read(localFile(indexUrl)))) {
	if (new URL(sitemapUrl).origin !== origin) errors.push(`Sitemap auf fremder Domain: ${sitemapUrl}`);
	const file = localFile(sitemapUrl);
	if (!existsSync(join(dist, file))) {
		errors.push(`Sitemap fehlt: ${sitemapUrl}`);
		continue;
	}
	for (const url of locs(read(file))) {
		if (new URL(url).origin !== origin) errors.push(`URL auf fremder Domain: ${url}`);
		listed.add(decodeURIComponent(new URL(url).pathname));
	}
}

// Gebaute Seiten
const skipDirs = new Set(['_astro', 'pagefind']);
const pages = new Set();
const walk = (dir) => {
	for (const entry of readdirSync(dir, { withFileTypes: true })) {
		const path = join(dir, entry.name);
		if (entry.isDirectory()) {
			if (!skipDirs.has(entry.name)) walk(path);
			continue;
		}
		if (!entry.name.endsWith('.html') || path === join(dist, '404.html')) continue;
		if (/<meta[^>]+name="robots"[^>]+noindex/i.test(readFileSync(path, 'utf8'))) continue;
		const rel = '/' + relative(dist, path).split(sep).join('/');
		pages.add(rel.endsWith('/index.html') ? rel.slice(0, -'index.html'.length) : rel);
	}
};
walk(dist);

for (const page of pages) if (!listed.has(page)) errors.push(`Seite fehlt in der Sitemap: ${page}`);
for (const url of listed) if (!pages.has(url)) errors.push(`Sitemap verweist auf keine gebaute Seite: ${url}`);

if (errors.length) {
	console.error(`check-sitemap: ${errors.length} Problem(e)\n  ${errors.join('\n  ')}`);
	process.exit(1);
}
console.log(`check-sitemap: OK – ${listed.size} Seiten in der Sitemap, robots.txt zeigt auf ${indexUrl}`);
