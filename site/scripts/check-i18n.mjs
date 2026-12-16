// Prüft vor `astro build`, dass jede deutsche Hilfeseite eine englische Fassung unter en/ hat (gleicher
// Pfad und Dateiname) und umgekehrt – sonst bricht der Build ab. Zusätzlich warnt es (ohne Abbruch), wenn
// eine deutsche Seite neuer ist als ihre Übersetzung: laut Git-Historie oder weil nur die deutsche Datei
// uncommittete Änderungen hat. Im Pages-Workflow (flacher Checkout) entfallen die Warnungen.
import { execFileSync } from 'node:child_process';
import { readdirSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const docs = fileURLToPath(new URL('../src/content/docs/', import.meta.url));
const EN = 'en';

const list = (dir) =>
	readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
		const path = join(dir, e.name);
		if (e.isDirectory()) return list(path);
		return /\.mdx?$/.test(e.name) ? [relative(docs, path).split(sep).join('/')] : [];
	});

const all = list(docs);
const german = all.filter((p) => !p.startsWith(`${EN}/`));
const english = new Set(all.filter((p) => p.startsWith(`${EN}/`)).map((p) => p.slice(EN.length + 1)));

const errors = [];
for (const page of german) if (!english.has(page)) errors.push(`Englische Fassung fehlt: src/content/docs/${EN}/${page}`);
for (const page of english) if (!german.includes(page)) errors.push(`Englische Seite ohne deutsches Original: src/content/docs/${EN}/${page}`);

if (errors.length) {
	console.error(
		`check-i18n: ${errors.length} Problem(e) – jede Hilfeseite gibt es auf Deutsch und Englisch (siehe CLAUDE.md, Anwenderhilfe)\n  ${errors.join('\n  ')}`,
	);
	process.exit(1);
}

// Veraltete Übersetzungen (nur Hinweis)
const git = (...args) => {
	try {
		return execFileSync('git', args, { cwd: docs, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
	} catch {
		return '';
	}
};
const lastCommit = (file) => Number(git('log', '-1', '--format=%ct', '--', file)) || 0;
const root = git('rev-parse', '--show-toplevel').trim();
const dirty = new Set(
	git('-c', 'core.quotePath=false', 'status', '--porcelain', '--untracked-files=all', '--', '.')
		.split('\n')
		.filter(Boolean)
		.map((line) => relative(docs, join(root, line.slice(3))).split(sep).join('/')),
);
const stale = german.filter((page) => {
	const en = `${EN}/${page}`;
	if (dirty.has(en)) return false;
	if (dirty.has(page)) return true;
	return lastCommit(page) > lastCommit(en);
});
for (const page of stale)
	console.warn(`check-i18n: Hinweis – ${page} wurde nach ${EN}/${page} geändert. Übersetzung nachziehen.`);

console.log(`check-i18n: OK – ${german.length} Seiten auf Deutsch und Englisch${stale.length ? `, ${stale.length} Übersetzung(en) evtl. veraltet` : ''}`);
