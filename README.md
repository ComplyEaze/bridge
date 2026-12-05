# ComplyEaze Bridge: TallyPrime MCP server for Claude Desktop

[![ComplyEaze Bridge MCP server – quality and maintenance score on Glama](https://glama.ai/mcp/servers/ComplyEaze/bridge/badges/score.svg)](https://glama.ai/mcp/servers/ComplyEaze/bridge)

<!-- llms:begin -->
**Ask your client's Tally books in plain English.**

ComplyEaze Bridge connects Claude Desktop to the TallyPrime (also written Tally Prime) on your own computer. You ask a
question in the chat, and Bridge reads the answer from your books. It can also prepare Journal, Payment, Receipt and
Contra vouchers as a file that you check and import into TallyPrime yourself. It is built for chartered accountants,
CA firms and accountants, and it is open source (Apache-2.0).

As installed, Bridge only reads your books and prepares files; it never posts to Tally. If you turn posting on, it
can post vouchers and GST Sales invoices into Tally, each only after you approve it.

**Current release:** <!-- managed:current-release -->[`mcp-v0.8.0`](https://github.com/ComplyEaze/bridge/releases/latest) (3 December 2026)<!-- /managed:current-release -->,
a Claude Desktop extension for Windows x64 and Apple Silicon Macs. You download one `.mcpb` file and add it in
Claude Desktop's settings. It is not yet code-signed, so your computer cannot confirm who made it: download it only
from the page below. MCP (Model Context Protocol) is the standard way AI apps such as Claude Desktop connect to other
programs; Bridge has not been run in other MCP clients.

**[Download](https://bridge.complyeaze.com/download.html)** · [Install guide](./docs/agent/INSTALL.md) ·
[Security and privacy](./docs/security-and-privacy.md) · [What changed](./CHANGELOG.md) ·
[Questions](https://bridge.complyeaze.com/faq.html) ·
[Connect Claude to TallyPrime](./docs/guides/connect-claude-to-tallyprime.md) ·
[Choose a TallyPrime MCP server safely](./docs/guides/choose-a-tallyprime-mcp-server-safely.md)

## What you can ask

Try these on a test company first. Give the dates in your question.

| You type in Claude | What Bridge reads | Good to know |
| --- | --- | --- |
| "Which company is open in Tally?" | The companies loaded in TallyPrime | Start here |
| "Show the trial balance for 1 April to 31 March." | The ledger-wise Trial Balance | |
| "Show the outstanding receivables and payables, with ageing, as of 31 March." | Receivables and payables, top parties, open bills | |
| "Show the movement in the Rent ledger from 1 April to 30 June." | One ledger's opening, debits, credits and closing | |
| "Find the March vouchers whose narration mentions advance." | The vouchers in a period, searched or added up | Checked on one synthetic book, not a large one |
| "Give me the Profit and Loss and Balance Sheet for 1 April to 31 March." | Both, by primary group | Partly: a book with stock items is read only when Tally's own closing stock closes every gap |
| "Check these ledger names against the book before I post: …" | Which names exist, and which are near-misses | Run it before you build a voucher file |

**At a glance, release 0.8.0.** It also reads Tally's own Cash Flow, month-wise Sales and Purchase Registers, Negative
Stock and Negative Ledgers lists, GSTR-1 status flags and closing stock (small books only). From a password-protected
SBI, HDFC, Union Bank of India or Bank of Baroda PDF statement it proposes Payment, Receipt and Contra vouchers as a
file you check and import yourself; it has not yet been run on a real bank statement. It also reads a bank's own CSV
statement export, in the one layout measured. Not in this release: GST returns
or GSTR-2B matching, making purchase invoices or GST entries other than a GST Sales invoice with posting on, and Tally's
Funds Flow and Ratio Analysis reports. Every tool that
release 0.8.0 installs, and the limits of each, is in [the agent guide](./docs/agent/README.md#tools-at-a-glance).
Check any figure you rely on against Tally.

## How it works

```mermaid
flowchart LR
  subgraph pc["Your computer"]
    claude["Claude Desktop"]
    bridge["ComplyEaze Bridge"]
    tally[("TallyPrime<br/>your books")]
    log[["Receipt of each call<br/>no figures"]]
    ok{{"Your approval window<br/>only if posting is on"}}
  end
  ai["Your AI provider<br/>for Claude, Anthropic"]
  claude <-->|"the chat, including what Bridge read"| ai
  claude <-->|"a question, then what it read"| bridge
  bridge <-->|"local connection only"| tally
  bridge -.-> log
  bridge -.->|"a post waits here"| ok
  ok -.->|"only what you approve"| tally
```

**What it does not do.** Bridge talks to Tally only on your own computer. It cannot be pointed at a remote Tally host,
and the Tally path uploads nothing to ComplyEaze: nothing in it sends your books to a server of ours. What Claude reads
does go to your AI provider, as part of the chat. Bridge does not post anything without a separate, explicit step
after the file is prepared. It is not a Tally replacement, a reporting suite or a filing tool.

## Is it safe for client books?

- **What your AI provider sees.** Among other things: company, party and ledger names, amounts, dates, narrations,
  references and GSTINs, and PAN and bank details when it reads ledger details. The **Response redaction** setting can
  shorten names or drop narrations. Neither hides amounts. [The full list](./docs/security-and-privacy.md).
- **Posting is off by default in a new install.** An update can keep an older setting, so
  [check it after updating](./docs/agent/INSTALL.md#remove-or-update-it). If you turn it on, each post waits for your
  approval in a separate ComplyEaze Bridge window. No Bridge tool lets the assistant approve it.
- **Creating ledgers and stock items is a second setting, also off by default**, and it works only with posting on.
  Each create waits for your approval in its own window.
- **Every tool call leaves a receipt** in a log on your computer, with no figures, whether the call succeeds or is
  refused.
- **You accept the Terms of Use first.** Until you tick that setting, every tool refuses.

> [!IMPORTANT]
> Bridge is still being developed and a release may contain errors. Try it on a test company first, and keep current
> backups.

## Install

You need a Windows PC (x64) or a Mac with an Apple chip, TallyPrime on that same computer, and the Claude Desktop
program (Claude in a web browser will not work). On Windows you also need Microsoft's Visual C++ Redistributable (x64).

| Step | What to do |
| --- | --- |
| 0. Mac only | Tally runs inside Windows on your Mac, so the Mac must reach it. See [Step 0](./docs/agent/INSTALL.md#step-0-mac-only-let-the-mac-reach-tally). |
| 1. Turn on Tally's gateway | In TallyPrime press **F1**, then **Settings**, **Connectivity**, **Client/Server configuration**. Set **TallyPrime acts as** to **Both**, note the **Port** (usually 9000), save with **Ctrl+A** and restart Tally. Open `http://localhost:9000/status` in a browser: a short line about Tally means it worked. |
| 2. Download | Get the `.mcpb` file for your computer from the [Download page](https://bridge.complyeaze.com/download.html). |
| 3. Add it to Claude Desktop | **Settings**, **Extensions**, **Advanced settings**, **Install Extension…**, choose the file, click **Install**, then **Install** again in the small box. |
| 4. Fill in the settings | Tick the Terms of Use, type your Tally port, and leave the rest as they are. Click **Save**. |
| 5. Restart Claude Desktop | Quit it fully (closing the window is not enough) and open it again. |
| 6. Ask | In a new chat type "Which company is open in Tally?" and click **Allow once**. |

With the gateway on, Tally may also answer other computers on your network. Read the caution in
[Step 1 of the install guide](./docs/agent/INSTALL.md#step-1-let-tally-answer-on-your-computer) before you turn it on.
Bridge does not update itself: look for a newer version on the
[releases page](https://github.com/ComplyEaze/bridge/releases). The guide also covers what to do if something goes
wrong, how to update, and [how to check your download](./docs/agent/INSTALL.md#for-it-staff).

## Before you turn on posting

Posting lets Claude make an entry in Tally, each only after you approve it: one Journal, Payment, Receipt or Contra,
or a saved batch of up to 50 of them, or one GST Sales invoice for a supply within the company's own state (never in
a batch). Four known limits remain:

1. There is no undo. A wrong post must be corrected by hand in Tally.
2. A company renamed to, or opened under, the target company's name just after Bridge's last check could still receive
   the voucher, if it has the voucher's ledgers.
3. A ledger renamed and replaced in that same moment could receive the entry, and not every such change is noticed.
4. The approval window covers only ComplyEaze Bridge. Another Tally connector in the same Claude Desktop that can
   change entries can do so without it.

A second setting, **Allow creating ledgers and stock items in Tally (needs voucher posting on)**, is also off by
default. With it and posting on, Bridge can create new ledgers (one at a time, or 2 to 10 together) and one new stock
item at a time, copied from an existing one, each after you approve it in its own window. Bridge cannot undo a create
either: correct a wrong ledger or stock item by hand in Tally. This setting has not yet been tried in Claude Desktop.

On Windows the approval window also takes the keyboard, so stop typing in Tally until you have answered it with the
mouse. Batches have two more limits. Read [the limits of posting](./docs/agent/INSTALL.md#the-limits-of-posting)
before you switch the setting on.

## What has been run against a real TallyPrime

Each release package is built and launched, its tool list checked and a synthetic encrypted bank statement parsed,
without Tally. We have not yet run the published 0.8.0 file against TallyPrime. The program in the published Windows
0.7.0 file had one read-only run against TallyPrime 7.2 Silver, on one synthetic company, started by our test client
rather than from Claude Desktop. The published 0.6.0 file posted one Contra to a synthetic company on 16 October 2026
([#1780](https://github.com/ComplyEaze/bridge/issues/1780)). The published Mac files of 0.7.0 and 0.8.0 have not been
run against TallyPrime.
Every run, and what was not run, is in
[the run record](./docs/agent/README.md#what-has-been-run-against-a-real-tallyprime).

## Not in the latest release

- GST returns; other GST or tax entries; sales Credit and Debit Notes and GST Purchase invoices (in source, not yet released;
  no Purchase has yet been posted and verified end to end in a lab)
- Deleting or undoing a posted voucher (correct it in Tally)
- Reliable reads on very large books: they can fail or take longer than the assistant waits
- A base currency other than INR; a book with several currencies is read only in part
- Many reads in TallyPrime Education mode ([details](./docs/agent/README.md#not-in-the-latest-release-in-full))
- Tally Cloud Access or any remote Tally host
- Intel Macs, and a code-signed installer
<!-- llms:end -->

## Cost and help

ComplyEaze has not set a price for ComplyEaze Bridge and does not sell licences to it; there is no account with us,
subscription or licence key. You need your own TallyPrime licence and Claude Desktop. Support and updates are not
guaranteed, and our liability is limited: read the [Terms of Use](https://bridge.complyeaze.com/terms.html) before
client work.

- Questions: [open an issue](https://github.com/ComplyEaze/bridge/issues), without client names or figures.
- Security problems: [SECURITY.md](./SECURITY.md).
- Developers: the [contributor guide](./CONTRIBUTING.md) and the [source MCP setup](./docs/agent/README.md).

## License

Bridge is licensed under the [Apache License, Version 2.0](./LICENSE). Attribution notices are in [NOTICE](./NOTICE).
The ComplyEaze logo and icon files are not licensed under Apache-2.0; see [NOTICE](./NOTICE) and
[TRADEMARKS.md](./TRADEMARKS.md). Tally and TallyPrime are trade marks of Tally Solutions Pvt. Ltd. ComplyEaze Bridge is
independent and is not affiliated with or endorsed by Tally Solutions; it uses these names only to describe
compatibility. The historical `v0.1.0` release remains under the MIT license shipped with that tag;
current development source is version `0.8.0` under Apache-2.0.
