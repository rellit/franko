// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

// GitHub Pages mit eigener Domain: https://franko-mail.org/ (rellit.github.io/franko/ leitet dorthin um).
// Die Domain steht in den Repo-Einstellungen (Settings → Pages). Beim Deploy über GitHub Actions
// ignoriert GitHub eine CNAME-Datei, darum gibt es keine public/CNAME. Ohne `base` liegt die Site unter /.
export default defineConfig({
	site: 'https://franko-mail.org',
	integrations: [
		starlight({
			title: 'Franko',
			description: 'Schlanker, vollständiger IMAP-Mailclient für Windows, Linux und macOS.',
			logo: { src: './src/assets/logo.svg' },
			favicon: '/favicon.svg',
			defaultLocale: 'root',
			locales: { root: { label: 'Deutsch', lang: 'de' } },
			social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/rellit/franko' }],
			editLink: { baseUrl: 'https://github.com/rellit/franko/edit/main/site/' },
			customCss: ['./src/styles/custom.css'],
			lastUpdated: true,
			sidebar: [
				{ label: 'Erste Schritte', items: [{ autogenerate: { directory: 'erste-schritte' } }] },
				{ label: 'Lesen', items: [{ autogenerate: { directory: 'lesen' } }] },
				{ label: 'Ordnen', items: [{ autogenerate: { directory: 'ordnen' } }] },
				{ label: 'Schreiben', items: [{ autogenerate: { directory: 'schreiben' } }] },
				{ label: 'Sicherheit', items: [{ autogenerate: { directory: 'sicherheit' } }] },
				{ label: 'Referenz', items: [{ autogenerate: { directory: 'referenz' } }] },
				{ label: 'Hilfe', items: [{ autogenerate: { directory: 'hilfe' } }] },
				{ label: 'Über Franko', items: [{ autogenerate: { directory: 'ueber' } }] },
			],
		}),
	],
});
