import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

/**
 * Die Version von Franko, wie `[workspace.package]` in `Cargo.toml` sie nennt. Die Startseite
 * zeigt sie im Hinweis oben; der Release-Commit setzt sie, und weil `pages.yml` auch auf
 * Änderungen an `Cargo.toml` baut, steht nach jedem Release die neue Version auf der Seite.
 * Gelesen beim Bauen (`npm run build` läuft in `site/`), nicht im Browser.
 */
function read(): string {
	const cargo = readFileSync(resolve(process.cwd(), '..', 'Cargo.toml'), 'utf8');
	const section = cargo.split(/^\[workspace\.package\]\s*$/m)[1] ?? '';
	const version = section.split(/^\[/m)[0].match(/^version\s*=\s*"([^"]+)"/m)?.[1];
	if (!version) {
		throw new Error('Cargo.toml: keine Version unter [workspace.package]');
	}
	return version;
}

export const version = read();
/** Ohne Patch-Stand: „0.11“ für 0.11.0, so wie die Hilfe Versionen nennt. */
export const short = version.split('.').slice(0, 2).join('.');
