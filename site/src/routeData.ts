import { defineRouteMiddleware } from '@astrojs/starlight/route-data';

// Starlight setzt hreflang="x-default" auf die Standardsprache (Deutsch unter /). Für Suchende ohne
// passende Sprache soll aber Englisch gelten – wie bei der Weiterleitung in src/lang-redirect.js.
export const onRequest = defineRouteMiddleware((context) => {
	const { head } = context.locals.starlightRoute;
	const alternate = (lang: string) =>
		head.find((entry) => entry.tag === 'link' && entry.attrs?.rel === 'alternate' && entry.attrs?.hreflang === lang);
	const xDefault = alternate('x-default');
	const en = alternate('en');
	if (xDefault?.attrs && en?.attrs) xDefault.attrs.href = en.attrs.href;
});
