/**
 * Adresse des Kontakt-Relays ohne Schrägstrich am Ende. Das Relay liegt im Strax-Repository
 * (rellit/strax, `site/contact-relay`, Einrichtung in `docs/KONTAKT.md`) und läuft auf dem Server
 * von rellit.de. Es nimmt Nachrichten nur von Seiten an, die dort mit ihrem Origin als `[[site]]`
 * eingetragen sind, hier `https://franko-mail.org`. Für einen lokalen Test lenkt
 * PUBLIC_CONTACT_ENDPOINT das Formular woandershin.
 */
export const contactEndpoint: string = (
	import.meta.env.PUBLIC_CONTACT_ENDPOINT || 'https://rellit.de/api/contact'
).replace(/\/+$/, '');
