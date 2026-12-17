// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import { readFileSync } from 'node:fs';

// GitHub Pages mit eigener Domain: https://franko-mail.org/ (rellit.github.io/franko/ leitet dorthin um).
// Die Domain steht in den Repo-Einstellungen (Settings → Pages). Beim Deploy über GitHub Actions
// ignoriert GitHub eine CNAME-Datei, darum gibt es keine public/CNAME. Ohne `base` liegt die Site unter /.
// Sprachen: Deutsch (Quelle) unter /, Englisch unter /en/ (src/content/docs/en/, gleiche Dateinamen).
// src/lang-redirect.js leitet Besucher ohne deutschen Browser auf Englisch um, src/routeData.ts setzt
// hreflang="x-default" passend dazu auf die englische Seite.
export default defineConfig({
	site: 'https://franko-mail.org',
	integrations: [
		starlight({
			title: 'Franko',
			description: 'Schlanker, vollständiger IMAP-Mailclient für Windows, Linux und macOS.',
			logo: { src: './src/assets/logo.svg' },
			favicon: '/favicon.svg',
			defaultLocale: 'root',
			locales: {
				root: { label: 'Deutsch', lang: 'de' },
				en: { label: 'English', lang: 'en' },
			},
			head: [{ tag: 'script', content: readFileSync(new URL('./src/lang-redirect.js', import.meta.url), 'utf8') }],
			routeMiddleware: './src/routeData.ts',
			// Fußzeile mit Kontakt, Impressum und Datenschutz auf jeder Seite.
			components: { Footer: './src/components/Footer.astro' },
			social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/rellit/franko' }],
			editLink: { baseUrl: 'https://github.com/rellit/franko/edit/main/site/' },
			customCss: ['./src/styles/custom.css'],
			lastUpdated: true,
			sidebar: [
				{ label: 'Erste Schritte', translations: { en: 'Getting started' }, items: [{ autogenerate: { directory: 'erste-schritte' } }] },
				{ label: 'Lesen', translations: { en: 'Reading' }, items: [{ autogenerate: { directory: 'lesen' } }] },
				{ label: 'Ordnen', translations: { en: 'Organizing' }, items: [{ autogenerate: { directory: 'ordnen' } }] },
				{ label: 'Schreiben', translations: { en: 'Writing' }, items: [{ autogenerate: { directory: 'schreiben' } }] },
				{ label: 'Sicherheit', translations: { en: 'Security' }, items: [{ autogenerate: { directory: 'sicherheit' } }] },
				{ label: 'Referenz', translations: { en: 'Reference' }, items: [{ autogenerate: { directory: 'referenz' } }] },
				{ label: 'Hilfe', translations: { en: 'Help' }, items: [{ autogenerate: { directory: 'hilfe' } }] },
				// Impressum und Datenschutz stehen nur in der Fußzeile (src/components/Footer.astro).
				{ label: 'Über Franko', translations: { en: 'About Franko' }, items: [{ autogenerate: { directory: 'ueber' } }, 'kontakt'] },
			],
		}),
	],
});
