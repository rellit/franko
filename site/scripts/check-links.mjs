// Prüft nach `astro build` alle internen Links (<a href>) der gebauten Seiten: Ziel muss existieren,
// ein #Anker muss auf der Zielseite als id vorkommen. Fängt vor allem Anker, die nach dem Übersetzen
// einer Überschrift nicht mehr stimmen. Externe Links werden nicht geprüft.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const dist = fileURLToPath(new URL('../dist/', import.meta.url));
const origin = new URL(readFileSync(join(dist, 'robots.txt'), 'utf8').match(/^Sitemap:\s*(\S+)/m)[1]).origin;

const pages = [];
const walk = (dir) => {
	for (const e of readdirSync(dir, { withFileTypes: true })) {
		const path = join(dir, e.name);
		if (e.isDirectory()) {
			if (e.name !== '_astro' && e.name !== 'pagefind') walk(path);
		} else if (e.name.endsWith('.html')) pages.push(path);
	}
};
walk(dist);

const ids = new Map();
const idsOf = (file) => {
	if (!ids.has(file)) {
		const html = readFileSync(file, 'utf8');
		ids.set(file, new Set([...html.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1])));
	}
	return ids.get(file);
};
const fileFor = (pathname) => {
	const p = join(dist, decodeURIComponent(pathname));
	if (existsSync(p) && statSync(p).isFile()) return p;
	const index = join(p, 'index.html');
	return existsSync(index) ? index : null;
};

const errors = new Set();
for (const page of pages) {
	const rel = '/' + relative(dist, page).split(sep).join('/');
	const pageUrl = new URL(rel.replace(/index\.html$/, ''), origin);
	const html = readFileSync(page, 'utf8');
	for (const [, raw] of html.matchAll(/<a\s[^>]*?href="([^"]*)"/g)) {
		const href = raw.replaceAll('&amp;', '&');
		if (/^(mailto|tel|javascript):/i.test(href)) continue;
		const url = new URL(href, pageUrl);
		if (url.origin !== origin) continue;
		const target = fileFor(url.pathname);
		if (!target) {
			errors.add(`${rel}: Ziel fehlt: ${href}`);
			continue;
		}
		const anchor = decodeURIComponent(url.hash.slice(1));
		if (anchor && target.endsWith('.html') && !idsOf(target).has(anchor)) errors.add(`${rel}: Anker fehlt: ${href}`);
	}
}

if (errors.size) {
	console.error(`check-links: ${errors.size} defekte(r) Link(s)\n  ${[...errors].join('\n  ')}`);
	process.exit(1);
}
console.log(`check-links: OK – interne Links in ${pages.length} Seiten geprüft`);
