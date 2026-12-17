---
title: Licenses
description: Which license Franko is released under and which components it uses.
sidebar:
  order: 2
---

## Franko

Franko is released under the **MIT License**. You may use, copy, modify and distribute Franko free of charge — including in your own products — as long as the license notice is kept. You'll find the full text in the [`LICENSE`](https://github.com/rellit/franko/blob/main/LICENSE) file and in the **About Franko** dialog.

## Components used

Franko builds on many open-source libraries. So that Franko itself can be freely distributed under the MIT License, it only uses components with **permissive licenses**:

| License | Used for |
| --- | --- |
| MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, 0BSD, Unicode-3.0 and similar | Program libraries |
| Mozilla Public License 2.0 (only after approval, file-level) | Stylo, the CSS part of the HTML view |
| SIL Open Font License 1.1 | The Inter typeface |
| ISC | Icons from Lucide |

Components under licenses that come with obligations on redistribution (GPL, LGPL, AGPL) are excluded. That's why, for example, Franko doesn't ship its own spell-checking dictionaries but uses your system's instead.

With every build, a tool automatically checks all components and stops as soon as an unsuitable license shows up. The same tool generates the complete list you see in the app.

## The list in the app

Open **About Franko** and switch to the **Licenses** tab. It lists all included components with their version and license, with a summary per license at the top. You can search the list and filter it by license; clicking an entry shows the full license text.

![About Franko dialog with the license list](../../../../assets/screens/en/franko-about-light.png)
