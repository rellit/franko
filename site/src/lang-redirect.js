// Wird über `head` in astro.config.mjs in jede Seite eingebettet (läuft vor dem Rendern).
// Deutsch liegt unter /, Englisch unter /en/. Die Wahl im Sprachumschalter wird gespeichert und hat
// Vorrang; ohne Wahl entscheidet die erste Browsersprache: Deutsch (de, de-AT, de-CH …) → Deutsch,
// alles andere → Englisch. Suchmaschinen werden nie umgeleitet, sie finden die Sprachen über hreflang.
(() => {
	const KEY = 'franko-lang';
	const EN = /^\/en(\/|$)/;
	const langOf = (path) => (EN.test(path) ? 'en' : 'de');

	// Capture-Phase: läuft vor Starlights eigenem Handler, der sofort zur anderen Sprache navigiert.
	document.addEventListener(
		'change',
		(event) => {
			const select = event.target;
			if (select instanceof HTMLSelectElement && select.closest('starlight-lang-select')) {
				try {
					localStorage.setItem(KEY, langOf(select.value));
				} catch {}
			}
		},
		true,
	);

	if (/bot|crawl|spider|slurp|lighthouse/i.test(navigator.userAgent)) return;

	let wanted = null;
	try {
		wanted = localStorage.getItem(KEY);
	} catch {}
	if (wanted !== 'de' && wanted !== 'en') {
		const first = (navigator.languages && navigator.languages[0]) || navigator.language || '';
		wanted = /^de(-|$)/i.test(first) ? 'de' : 'en';
	}

	const { pathname, search, hash } = location;
	if (langOf(pathname) === wanted) return;
	const target = wanted === 'en' ? '/en' + pathname : pathname.replace(EN, '/');
	location.replace(target + search + hash);
})();
