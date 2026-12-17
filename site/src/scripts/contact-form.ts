import { type Challenge, solveChallengeWorkers } from "altcha/lib";
import Pbkdf2Worker from "altcha/workers/pbkdf2?worker";

// The same script runs on strax-edit.dev, franko-mail.org, timhaller.de and
// rellit.de; only the texts differ. It talks to the contact relay
// (site/contact-relay in the Strax repository): GET <endpoint>/challenge,
// then POST <endpoint>/message.

/** What the visitor reads. `{…}` are filled in by the script. */
export interface ContactTexts {
  /** BCP 47 language tag for times, such as `en` or `de`. */
  locale: string;
  checking: string;
  sending: string;
  sent: string;
  invalidName: string;
  invalidEmail: string;
  invalidMessage: string;
  /** The message has fewer words than the relay wants: `{min}`. */
  tooFewWords: string;
  /** The proof of work ran out, was wrong or was used before. */
  checkFailed: string;
  /** The mail server did not take the message. */
  notForwarded: string;
  /** The relay does not know this page. */
  notAllowed: string;
  unreachable: string;
  unknownError: string;
  /** Too many challenges from the visitor's network: `{limit}`, `{per}`. */
  tooManyAttempts: string;
  /** Too many messages from the visitor's network: `{limit}`, `{per}`. */
  tooManyMessages: string;
  /** Too many requests from everyone within minutes. */
  overloaded: string;
  /** The daily limit for everyone together is reached: `{limit}`. */
  dailyLimitReached: string;
  /** When the form takes messages again: `{time}`, `{relative}`. */
  retryAt: string;
  retryNow: string;
  /** Words for `{per}`, by window in seconds. */
  per: Record<number, string>;
}

/** A refusal by one of the relay's limits. */
interface Refusal {
  error: string;
  /** Seconds until the next try can pass. */
  retryAfter?: number;
  /** Events allowed per window. */
  limit?: number;
  /** Length of the window in seconds. */
  window?: number;
  /** Fewest words a message needs, for `too_few_words`. */
  minWords?: number;
}

/** Thrown when the relay refuses a request. */
class RefusedError extends Error {
  constructor(
    readonly refusal: Refusal,
    readonly step: "challenge" | "message",
  ) {
    super(refusal.error);
  }
}

const MINUTE = 60;
const HOUR = 60 * MINUTE;
/** More workers than this hardly help: the counter is found within ~7500 tries. */
const MAX_WORKERS = 8;

/**
 * Connects the form: on submit it fetches a challenge, solves it in Web
 * Workers, sends the message as JSON and reports the outcome below the
 * button. A refusal by a limit says which limit it was and when the form
 * takes the next message; until then the button stays disabled.
 */
export function connectContactForm(form: HTMLFormElement, texts: ContactTexts): void {
  const endpoint = form.dataset.endpoint?.replace(/\/+$/, "");
  const fields = form.querySelector("fieldset");
  const button = form.querySelector<HTMLButtonElement>("button[type=submit]");
  const status = form.querySelector<HTMLElement>(".form-status");
  if (!endpoint || !fields || !button || !status) {
    return;
  }
  // Without this script the form could not pass the spam check, so it
  // stays disabled until here.
  fields.disabled = false;
  let blockedUntil = 0;

  const report = (text: string, kind: "progress" | "success" | "error" | "limit") => {
    status.textContent = text;
    status.classList.toggle("form-error", kind === "error" || kind === "limit");
    status.classList.toggle("form-limit", kind === "limit");
    status.classList.toggle("form-success", kind === "success");
  };

  const block = (refusal: Refusal, step: "challenge" | "message") => {
    const wait = Math.max(1, refusal.retryAfter ?? HOUR);
    const until = Date.now() + wait * 1000;
    blockedUntil = until;
    button.disabled = true;
    report(`${limitReason(refusal, step, texts)} ${retryText(until, texts)}`, "limit");
    window.setTimeout(() => {
      if (blockedUntil === until) {
        blockedUntil = 0;
        button.disabled = false;
        report(texts.retryNow, "progress");
      }
    }, wait * 1000);
  };

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (button.disabled) {
      return;
    }
    button.disabled = true;
    report(texts.checking, "progress");
    try {
      const altcha = await proofOfWork(endpoint);
      report(texts.sending, "progress");
      await send(endpoint, form, altcha);
      form.reset();
      report(texts.sent, "success");
    } catch (error) {
      if (error instanceof RefusedError && error.refusal.retryAfter !== undefined) {
        block(error.refusal, error.step);
        return;
      }
      // fetch fails with a TypeError when the relay cannot be reached.
      const text =
        error instanceof RefusedError
          ? describe(error.refusal, texts)
          : error instanceof TypeError
            ? texts.unreachable
            : texts.unknownError;
      report(text, "error");
    } finally {
      if (blockedUntil === 0) {
        button.disabled = false;
      }
    }
  });
}

/** Fetches a challenge and solves it; returns what the relay checks. */
async function proofOfWork(endpoint: string): Promise<string> {
  const response = await fetch(`${endpoint}/challenge`, { cache: "no-store" });
  if (!response.ok) {
    throw new RefusedError(await readRefusal(response), "challenge");
  }
  const challenge: Challenge = await response.json();
  const solution = await solveChallengeWorkers({
    challenge,
    concurrency: Math.min(MAX_WORKERS, navigator.hardwareConcurrency || 2),
    createWorker: () => new Pbkdf2Worker(),
  });
  if (!solution) {
    throw new RefusedError({ error: "altcha_invalid" }, "challenge");
  }
  // The format the ALTCHA widget sends: base64 of the JSON, ASCII only.
  return btoa(JSON.stringify({ challenge, solution }));
}

async function send(endpoint: string, form: HTMLFormElement, altcha: string): Promise<void> {
  const data = new FormData(form);
  const response = await fetch(`${endpoint}/message`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      name: data.get("name") ?? "",
      email: data.get("email") ?? "",
      message: data.get("message") ?? "",
      altcha,
    }),
  });
  if (!response.ok) {
    throw new RefusedError(await readRefusal(response), "message");
  }
}

async function readRefusal(response: Response): Promise<Refusal> {
  try {
    const body = await response.json();
    const number = (value: unknown) => (typeof value === "number" ? value : undefined);
    return {
      error: typeof body.error === "string" ? body.error : "",
      retryAfter: number(body.retry_after),
      limit: number(body.limit),
      window: number(body.window),
      minWords: number(body.min_words),
    };
  } catch {
    return { error: "" };
  }
}

function describe(refusal: Refusal, texts: ContactTexts): string {
  switch (refusal.error) {
    case "invalid_name":
      return texts.invalidName;
    case "invalid_email":
      return texts.invalidEmail;
    case "invalid_message":
      return texts.invalidMessage;
    case "too_few_words":
      return texts.tooFewWords.replace("{min}", String(refusal.minWords ?? ""));
    case "altcha_expired":
    case "altcha_invalid":
    case "altcha_used":
      return texts.checkFailed;
    case "mail_failed":
      return texts.notForwarded;
    case "unknown_origin":
      return texts.notAllowed;
    default:
      return texts.unknownError;
  }
}

/** Why the form waits: which limit, in the visitor's words. */
function limitReason(refusal: Refusal, step: "challenge" | "message", texts: ContactTexts): string {
  const limit = String(refusal.limit ?? "");
  const per = texts.per[refusal.window ?? 0] ?? "";
  if (refusal.error === "busy") {
    return (refusal.window ?? 0) <= HOUR
      ? texts.overloaded
      : texts.dailyLimitReached.replace("{limit}", limit);
  }
  const text = step === "challenge" ? texts.tooManyAttempts : texts.tooManyMessages;
  return text.replace("{limit}", limit).replace("{per}", per);
}

/** "again at 14:32 (in 3 minutes)", with the weekday if not today. */
function retryText(until: number, texts: ContactTexts): string {
  const date = new Date(until);
  const today = date.toDateString() === new Date().toDateString();
  const time = new Intl.DateTimeFormat(texts.locale, {
    ...(today ? {} : { weekday: "long" }),
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
  const relative = new Intl.RelativeTimeFormat(texts.locale, { numeric: "auto" });
  const minutes = Math.ceil((until - Date.now()) / (MINUTE * 1000));
  const inWords =
    minutes < 90
      ? relative.format(Math.max(1, minutes), "minute")
      : relative.format(Math.ceil(minutes / 60), "hour");
  return texts.retryAt.replace("{time}", time).replace("{relative}", inWords);
}
