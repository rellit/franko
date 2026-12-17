import type { ContactTexts } from './contact-form';

/**
 * Die Texte des Kontaktformulars auf franko-mail.org je Sprache. Übernommen von strax-edit.dev,
 * das wie rellit.de dasselbe Skript nutzt.
 */
export const contactTexts: Record<'de' | 'en', ContactTexts> = {
	de: {
		locale: 'de',
		checking: 'Spamschutz läuft …',
		sending: 'Wird gesendet …',
		sent: 'Danke, deine Nachricht ist abgeschickt.',
		invalidName: 'Der Name darf höchstens 100 Zeichen lang sein und keinen Zeilenumbruch enthalten.',
		invalidEmail: 'Bitte prüf die E-Mail-Adresse.',
		invalidMessage: 'Bitte schreib eine Nachricht mit höchstens 5000 Zeichen.',
		tooFewWords:
			'Bitte schreib etwas mehr, mindestens {min} Wörter. Das Formular ist für echte Anfragen da, so bleibt Spam draußen.',
		checkFailed: 'Der Spamschutz hat nicht geklappt. Bitte schick die Nachricht noch einmal ab.',
		notForwarded:
			'Die Nachricht konnte nicht zugestellt werden. Versuch es bitte später noch einmal oder schreib eine E-Mail.',
		notAllowed: 'Diese Seite darf das Formular nicht nutzen. Schreib bitte eine E-Mail.',
		unreachable:
			'Der Server ist gerade nicht erreichbar. Versuch es bitte später noch einmal oder schreib eine E-Mail.',
		unknownError: 'Etwas ist schiefgegangen. Versuch es bitte später noch einmal oder schreib eine E-Mail.',
		tooManyAttempts:
			'Aus deinem Netz wurde der Spamschutz {per} {limit}-mal gestartet – öfter lässt das Formular es nicht zu.',
		tooManyMessages:
			'Aus deinem Netz kamen {per} schon {limit} Nachrichten – mehr nimmt das Formular von einem Netz nicht an, damit Spam draußen bleibt.',
		overloaded: 'Das Formular bekommt gerade ungewöhnlich viele Anfragen und macht eine kurze Pause.',
		dailyLimitReached:
			'Das Formular hat in den letzten 24 Stunden {limit} Nachrichten von allen Besuchern zusammen angenommen – mehr nimmt es an einem Tag nicht an.',
		retryAt: 'Wieder senden kannst du ab {time} Uhr ({relative}).',
		retryNow: 'Du kannst jetzt wieder senden.',
		per: { 60: 'innerhalb einer Minute', 3600: 'innerhalb einer Stunde', 86400: 'innerhalb eines Tages' },
	},
	en: {
		locale: 'en',
		checking: 'Running the spam check …',
		sending: 'Sending …',
		sent: 'Thank you, your message is on its way.',
		invalidName: 'The name may have at most 100 characters and no line breaks.',
		invalidEmail: 'Please check the e-mail address.',
		invalidMessage: 'Please write a message of at most 5000 characters.',
		tooFewWords:
			'Please write a little more, at least {min} words. The form is for real requests, and this keeps spam out.',
		checkFailed: 'The spam check did not pass. Please send again.',
		notForwarded: 'The message could not be delivered. Please try again later or write an e-mail.',
		notAllowed: 'This page may not use the form. Please write an e-mail instead.',
		unreachable: 'The server could not be reached. Please try again later or write an e-mail.',
		unknownError: 'Something went wrong. Please try again later or write an e-mail.',
		tooManyAttempts: 'Your network has started the spam check {limit} times {per}, the most the form allows.',
		tooManyMessages:
			'{limit} messages {per} have been sent from your network, the most the form takes from one network to keep spam out.',
		overloaded: 'The form is getting unusually many requests right now and pauses for a moment.',
		dailyLimitReached:
			'The form has taken {limit} messages from all visitors today, the most it takes in a day.',
		retryAt: 'You can send again at {time} ({relative}).',
		retryNow: 'You can send again now.',
		per: { 60: 'per minute', 3600: 'per hour', 86400: 'per day' },
	},
};
