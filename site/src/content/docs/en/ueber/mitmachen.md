---
title: Get involved
description: Report bugs, share ideas, and help with the code and the user guide.
sidebar:
  order: 3
---

Franko is developed in the open on GitHub: [github.com/rellit/franko](https://github.com/rellit/franko).

## Reporting bugs and sharing ideas

- **Bugs:** Open an [issue](https://github.com/rellit/franko/issues). How to gather helpful details is described under [Reporting a bug](../../hilfe/fehlerbehebung/#reporting-a-bug).
- **Ideas:** Also as an issue. Describe what you want to achieve, not just how. Franko is meant to stay lean; not every idea will fit, but every one gets read.
- **Security vulnerabilities:** please do **not** report them publicly. Use the "Report a vulnerability" feature in the repository's *Security* tab instead.

:::caution[Don't attach real emails]
Don't attach real emails, passwords or logs containing personal data to issues. Replace names, addresses and content with examples.
:::

## Improving the guide

This user guide lives in the [`site/`](https://github.com/rellit/franko/tree/main/site) folder of the repository and is written in Markdown. Each page is a file under `site/src/content/docs/` with the same path as its address; the English ones are under `en/`. Typos, unclear passages, missing explanations — all welcome.

## Working on the code

Franko is written in **Rust** with the **Iced** GUI library. Before you start:

1. Read the [README](https://github.com/rellit/franko#readme) and the roadmap under `docs/plan/`.
2. Announce larger changes in an issue first.
3. New dependencies must be under a permissive license (see [Licenses](../lizenzen/)); CI checks this.
4. Every change that users can see comes with the matching help page.

By contributing, you agree that your contribution will be published under the MIT License.
