#!/usr/bin/env python3
"""Erzeugt den Mail-Korpus für die Tests (M04). Alle Mails und Adressen sind erfunden.

Aufruf: python3 tests/fixtures/mails/generate.py
Schreibt je Fall <name>.eml und <name>.toml (Erwartung) in diesen Ordner.
"""

import base64
import os

HERE = os.path.dirname(os.path.abspath(__file__))


def write(name, raw, expected):
    with open(os.path.join(HERE, name + ".eml"), "wb") as f:
        f.write(raw)
    with open(os.path.join(HERE, name + ".toml"), "w", encoding="utf-8") as f:
        f.write(expected)


def crlf(text):
    return text.replace("\n", "\r\n")


def b64(data, width=76):
    s = base64.b64encode(data).decode()
    return "\r\n".join(s[i : i + width] for i in range(0, len(s), width))


# Binärer Anhang mit allen Bytewerten: prüft „Speichern“ byte-genau.
BINARY = bytes(range(256)) * 40 + b"\x00\r\n\r\n.\r\nEnde"


# 1 – UTF-8, quoted-printable
write(
    "utf8-qp",
    crlf(
        "From: Anna Beispiel <anna@example.org>\n"
        "To: Bob <bob@example.net>\n"
        "Subject: =?UTF-8?Q?Gr=C3=BC=C3=9Fe_aus_K=C3=B6ln?=\n"
        "Date: Mon, 14 Dec 2026 09:30:00 +0100\n"
        "Message-ID: <utf8-qp@example.org>\n"
        "MIME-Version: 1.0\n"
        "Content-Type: text/plain; charset=utf-8\n"
        "Content-Transfer-Encoding: quoted-printable\n"
        "\n"
        "Hallo Bob,=0A\n"
        "sch=C3=B6ne Gr=C3=BC=C3=9Fe und ein sehr langer Satz, der weich umbroch=\n"
        "en wurde.\n"
    ).encode(),
    'subject = "Grüße aus Köln"\n'
    'from = "Anna Beispiel <anna@example.org>"\n'
    'text_contains = ["schöne Grüße", "weich umbrochen wurde."]\n'
    "attachments = []\n",
)

# 2 – RFC 2047 in Betreff und Namen, gemischte Zeichensätze, benachbarte Wörter
write(
    "rfc2047",
    crlf(
        "From: =?ISO-8859-1?Q?J=F6rg_M=FCller?= <joerg@example.org>\n"
        "To: =?UTF-8?B?w4Rnbm9z?= <agnes@example.net>\n"
        "Subject: =?UTF-8?B?w4RyZ2VyIG1pdA==?=\n =?UTF-8?Q?_=C3=9Cmlauten?= und =?windows-1252?Q?=80uro?=\n"
        "Date: Tue, 1 Dec 2026 12:00:00 +0000\n"
        "Content-Type: text/plain; charset=iso-8859-1\n"
        "Content-Transfer-Encoding: 8bit\n"
        "\n"
    ).encode()
    + "Straße\r\n".encode("iso-8859-1"),
    'subject = "Ärger mit Ümlauten und €uro"\n'
    'from = "Jörg Müller <joerg@example.org>"\n'
    'text_contains = ["Straße"]\n'
    "attachments = []\n",
)

# 3 – RFC 6532: UTF-8 direkt im Kopf
write(
    "rfc6532",
    (
        "From: Zoë Ünal <zoë@exämple.org>\r\n"
        "To: 李 <li@example.cn>\r\n"
        "Subject: Résumé für 東京\r\n"
        "Date: Wed, 2 Dec 2026 08:00:00 +0900\r\n"
        "Content-Type: text/plain; charset=utf-8\r\n"
        "\r\n"
        "Inhalt mit 東京 und Ümlauten.\r\n"
    ).encode("utf-8"),
    'subject = "Résumé für 東京"\n'
    'from = "Zoë Ünal <zoë@exämple.org>"\n'
    'text_contains = ["東京 und Ümlauten"]\n'
    "attachments = []\n",
)

# 4 – UTF-7 im Text
write(
    "utf7",
    crlf(
        "From: sieben@example.org\n"
        "Subject: UTF-7\n"
        "Content-Type: text/plain; charset=utf-7\n"
        "\n"
    ).encode()
    + "Hallo Gruß – ☺ Ende\r\n".encode("utf-7"),
    'subject = "UTF-7"\n'
    'from = "sieben@example.org"\n'
    'text_contains = ["Hallo Gruß – ☺ Ende"]\n'
    "attachments = []\n",
)

# 5 – ISO-2022-JP in Kopf und Text
jp_subject = "会議の件"
jp_body = "明日の会議は十時からです。\r\n"
write(
    "iso-2022-jp",
    crlf(
        "From: =?ISO-2022-JP?B?" + base64.b64encode("山田".encode("iso2022_jp")).decode() + "?= <yamada@example.jp>\n"
        "Subject: =?ISO-2022-JP?B?" + base64.b64encode(jp_subject.encode("iso2022_jp")).decode() + "?=\n"
        "Content-Type: text/plain; charset=ISO-2022-JP\n"
        "Content-Transfer-Encoding: 7bit\n"
        "\n"
    ).encode()
    + jp_body.encode("iso2022_jp"),
    'subject = "会議の件"\n'
    'from = "山田 <yamada@example.jp>"\n'
    'text_contains = ["明日の会議は十時からです。"]\n'
    "attachments = []\n",
)

# 6 – kaputte Kopfzeilen
write(
    "broken-headers",
    (
        b"Subject: =?UTF-8?B?nicht-zu-Ende\r\n"
        b"Diese Zeile hat keinen Doppelpunkt\r\n"
        b"Date: irgendwann gestern\r\n"
        b"From: \"Unvollst\xc3\xa4ndig <halb@example.org\r\n"
        b"X-Sehr-Lang: " + b"x" * 3000 + b"\r\n"
        b"Content-Type: text/plain; charset=gibts-nicht\r\n"
        b"\r\n"
        b"Text trotz allem.\r\n"
    ),
    'subject = "=?UTF-8?B?nicht-zu-Ende"\n'
    'text_contains = ["Text trotz allem."]\n'
    "attachments = []\n",
)

# 7 – format=flowed mit Zitaten und delsp
write(
    "flowed",
    crlf(
        "From: fliess@example.org\n"
        "Subject: Flowed\n"
        "Content-Type: text/plain; charset=utf-8; format=flowed; delsp=yes\n"
        "\n"
        "Ein Absatz, der \n"
        "weich umbrochen \n"
        "ist.\n"
        ">> Ebene zwei \n"
        ">> geht weiter.\n"
        "> Ebene eins.\n"
        ">>> Ebene drei.\n"
        "Zusammen\n"
        "gesetzt\n"
        "-- \n"
        "Signatur\n"
    ).encode(),
    'subject = "Flowed"\n'
    'from = "fliess@example.org"\n'
    "lines = [\n"
    '  [0, "Ein Absatz, derweich umbrochenist."],\n'
    '  [2, "Ebene zweigeht weiter."],\n'
    '  [1, "Ebene eins."],\n'
    '  [3, "Ebene drei."],\n'
    '  [0, "Zusammen"],\n'
    '  [0, "gesetzt"],\n'
    '  [0, "-- "],\n'
    '  [0, "Signatur"],\n'
    "]\n"
    "attachments = []\n",
)

# 8 – Zitatebenen ohne flowed
write(
    "quotes",
    crlf(
        "From: zitat@example.org\n"
        "Subject: Re: Re: Zitate\n"
        "Content-Type: text/plain; charset=us-ascii\n"
        "\n"
        "Antwort.\n"
        "> Erste Ebene\n"
        "> > Zweite Ebene\n"
        ">>> Dritte Ebene\n"
    ).encode(),
    'subject = "Re: Re: Zitate"\n'
    'from = "zitat@example.org"\n'
    "lines = [\n"
    '  [0, "Antwort."],\n'
    '  [1, "Erste Ebene"],\n'
    '  [2, "Zweite Ebene"],\n'
    '  [3, "Dritte Ebene"],\n'
    "]\n"
    "attachments = []\n",
)

# 9 – multipart/alternative: Text wird bevorzugt, HTML bleibt erhalten
write(
    "alternative",
    crlf(
        "From: news@example.org\n"
        "Subject: Alternative\n"
        "MIME-Version: 1.0\n"
        'Content-Type: multipart/alternative; boundary="alt"\n'
        "\n"
        "--alt\n"
        "Content-Type: text/plain; charset=utf-8\n"
        "\n"
        "Die Textfassung.\n"
        "--alt\n"
        "Content-Type: text/html; charset=utf-8\n"
        "\n"
        "<html><body><p>Die <b>HTML</b>-Fassung.</p></body></html>\n"
        "--alt--\n"
    ).encode(),
    'subject = "Alternative"\n'
    'from = "news@example.org"\n'
    'text_contains = ["Die Textfassung."]\n'
    'html_contains = ["<b>HTML</b>"]\n'
    "attachments = []\n",
)

# 10 – nur HTML: Text wird aus dem HTML gewonnen
write(
    "html-only",
    crlf(
        "From: html@example.org\n"
        "Subject: Nur HTML\n"
        "Content-Type: text/html; charset=utf-8\n"
        "\n"
        "<html><head><style>p{color:red}</style></head><body><p>Erster Absatz</p><p>Zweiter &amp; letzter</p></body></html>\n"
    ).encode(),
    'subject = "Nur HTML"\n'
    'from = "html@example.org"\n'
    'text_contains = ["Erster Absatz", "Zweiter & letzter"]\n'
    "attachments = []\n",
)

# 11 – Binäranhang mit Umlaut im Namen (RFC 2231)
write(
    "attachment",
    crlf(
        "From: anhang@example.org\n"
        "Subject: Anhang\n"
        "MIME-Version: 1.0\n"
        'Content-Type: multipart/mixed; boundary="mix"\n'
        "\n"
        "--mix\n"
        "Content-Type: text/plain; charset=utf-8\n"
        "\n"
        "Siehe Anhang.\n"
        "--mix\n"
        "Content-Type: application/octet-stream\n"
        "Content-Disposition: attachment; filename*=UTF-8''Pr%C3%BCfbericht%20%C3%9C.bin\n"
        "Content-Transfer-Encoding: base64\n"
        "\n"
    ).encode()
    + b64(BINARY).encode()
    + b"\r\n--mix\r\nContent-Type: text/plain; charset=utf-8; name=notiz.txt\r\n"
    b"Content-Disposition: attachment; filename=notiz.txt\r\n\r\nNotiz\r\n--mix--\r\n",
    'subject = "Anhang"\n'
    'from = "anhang@example.org"\n'
    'text_contains = ["Siehe Anhang."]\n'
    'attachments = ["Prüfbericht Ü.bin", "notiz.txt"]\n'
    'binary_attachment = "Prüfbericht Ü.bin"\n',
)

# 12 – weitergeleitete Mail als message/rfc822
inner = crlf(
    "From: Ursprung <orig@example.org>\n"
    "Subject: Die eigentliche Nachricht\n"
    "Content-Type: text/plain; charset=utf-8\n"
    "\n"
    "Innerer Text.\n"
)
write(
    "forwarded",
    crlf(
        "From: weiter@example.org\n"
        "Subject: Fwd: Die eigentliche Nachricht\n"
        "MIME-Version: 1.0\n"
        'Content-Type: multipart/mixed; boundary="fw"\n'
        "\n"
        "--fw\n"
        "Content-Type: text/plain; charset=utf-8\n"
        "\n"
        "Schau mal.\n"
        "--fw\n"
        "Content-Type: message/rfc822\n"
        "\n"
    ).encode()
    + inner.encode()
    + b"--fw--\r\n",
    'subject = "Fwd: Die eigentliche Nachricht"\n'
    'from = "weiter@example.org"\n'
    'text_contains = ["Schau mal."]\n'
    'attachments = ["Die eigentliche Nachricht.eml"]\n'
    'embedded_subjects = ["Die eigentliche Nachricht"]\n'
    'embedded_text = "Innerer Text."\n',
)

# 13 – windows-1252, ohne Content-Transfer-Encoding
write(
    "windows-1252",
    crlf(
        "From: alt@example.org\n"
        "Subject: Windows\n"
        "Content-Type: text/plain; charset=windows-1252\n"
        "\n"
    ).encode()
    + "„Anführungszeichen“ – 5 €\r\n".encode("cp1252"),
    'subject = "Windows"\n'
    'from = "alt@example.org"\n'
    'text_contains = ["„Anführungszeichen“ – 5 €"]\n'
    "attachments = []\n",
)

# 14 – nur Kopf, kein Text
write(
    "no-body",
    crlf("From: leer@example.org\nSubject: Leer\n\n").encode(),
    'subject = "Leer"\n'
    'from = "leer@example.org"\n'
    "attachments = []\n",
)

# 15 – verschachtelt: mixed > alternative > related mit Inline-Bild
png = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="
)
write(
    "nested",
    crlf(
        "From: tief@example.org\n"
        "Subject: Verschachtelt\n"
        "MIME-Version: 1.0\n"
        'Content-Type: multipart/mixed; boundary="a"\n'
        "\n"
        "--a\n"
        'Content-Type: multipart/alternative; boundary="b"\n'
        "\n"
        "--b\n"
        "Content-Type: text/plain; charset=utf-8\n"
        "\n"
        "Text in der Tiefe.\n"
        "--b\n"
        'Content-Type: multipart/related; boundary="c"\n'
        "\n"
        "--c\n"
        "Content-Type: text/html; charset=utf-8\n"
        "\n"
        '<p>Bild: <img src="cid:punkt@example.org"></p>\n'
        "--c\n"
        "Content-Type: image/png\n"
        "Content-ID: <punkt@example.org>\n"
        "Content-Transfer-Encoding: base64\n"
        "\n"
    ).encode()
    + b64(png).encode()
    + crlf(
        "\n--c--\n"
        "--b--\n"
        "--a\n"
        "Content-Type: application/pdf; name=\"rechnung.pdf\"\n"
        "Content-Disposition: attachment\n"
        "Content-Transfer-Encoding: base64\n"
        "\n"
        "JVBERi0xLjQK\n"
        "--a--\n"
    ).encode(),
    'subject = "Verschachtelt"\n'
    'from = "tief@example.org"\n'
    'text_contains = ["Text in der Tiefe."]\n'
    'html_contains = ["cid:punkt@example.org"]\n'
    'attachments = ["Anhang 1.png", "rechnung.pdf"]\n',
)

# 16 – Mail mit nackten LF statt CRLF
write(
    "bare-lf",
    b"From: lf@example.org\nSubject: Nur LF\nContent-Type: text/plain; charset=utf-8\n\nZeile eins\n> Zitat\n",
    'subject = "Nur LF"\n'
    'from = "lf@example.org"\n'
    "lines = [\n"
    '  [0, "Zeile eins"],\n'
    '  [1, "Zitat"],\n'
    "]\n"
    "attachments = []\n",
)

print("Korpus geschrieben nach", HERE)
