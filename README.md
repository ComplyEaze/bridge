# ComplyEaze Bridge: TallyPrime MCP server for Claude Desktop

[![Latest release](https://img.shields.io/github/v/release/ComplyEaze/bridge?label=latest%20release)](https://github.com/ComplyEaze/bridge/releases/latest)
[![Licence: Apache-2.0](https://img.shields.io/badge/licence-Apache--2.0-blue)](./LICENSE)
[![Platform: Windows x64 and Apple Silicon Macs](https://img.shields.io/badge/platform-Windows%20x64%20%7C%20Apple%20Silicon%20Mac-lightgrey)](https://bridge.complyeaze.com/download.html)
[![ComplyEaze Bridge MCP server – quality and maintenance score on Glama](https://glama.ai/mcp/servers/ComplyEaze/bridge/badges/score.svg)](https://glama.ai/mcp/servers/ComplyEaze/bridge)

<!-- llms:begin -->
**Ask your client's Tally books in plain English.**

- **For** Indian chartered accountants, CA firms and accountants whose books are in TallyPrime.
- **Ask** Claude Desktop: "Show the trial balance for FY 2025-26." "Who owes us money, and for how long?" "What moved
  in the Rent ledger from 1 April to 30 June 2026?"
- **Runs on your PC** and talks to TallyPrime through this computer's local port. What Claude reads goes to your AI
  provider as part of the chat.

As installed, Bridge only reads your books and prepares files; it never posts to Tally. If you turn posting on,
each post waits for your approval.

**Current release:** <!-- managed:current-release -->[`mcp-v0.9.0`](https://github.com/ComplyEaze/bridge/releases/latest) (5 December 2026)<!-- /managed:current-release -->,
a Claude Desktop extension for Windows x64 and Apple Silicon Macs. You download one `.mcpb` file and add it in
Claude Desktop's settings. It is not yet code-signed, so your computer cannot confirm who made it: download it only
from the page below.

**[Download](https://bridge.complyeaze.com/download.html)** · [Install guide](./docs/agent/INSTALL.md) ·
[Security and privacy](./docs/security-and-privacy.md) · [What changed](./CHANGELOG.md) ·
[Questions](https://bridge.complyeaze.com/faq.html) ·
[Connect Claude to TallyPrime](./docs/guides/connect-claude-to-tallyprime.md) ·
[Choose a TallyPrime MCP server safely](./docs/guides/choose-a-tallyprime-mcp-server-safely.md)

## Ask it things like

Try these on a test company first, and give the dates in your question. Check any figure you rely on against Tally.

| You type in Claude | Tool it uses |
| --- | --- |
| "Which company is open in Tally?" | `list_companies`<br/><sub>Start here</sub> |
| "Show the trial balance for 1 April 2025 to 31 March 2026." | `trial_balance` |
| "Show the outstanding receivables and payables, with ageing, as of 31 March." | `outstandings` |
| "Show the movement in the Rent ledger from 1 April to 30 June." | `ledger_movement` |
| "Find the March vouchers whose narration mentions advance." | `vouchers`<br/><sub>Checked on one synthetic book, not a large one</sub> |
| "Give me the Profit and Loss and Balance Sheet for 1 April to 31 March." | `profit_and_loss`, `balance_sheet`<br/><sub>Partly: a book with stock items is read only when Tally's own closing stock closes every gap</sub> |
| "Check these ledger names against the book before I post: …" | `validate_masters`<br/><sub>Run it before you build a voucher file</sub> |
| "Make a Payment of 25,000 from HDFC Bank to Rent dated 30 June 2026, and post it once I approve it." | `build_import_xml`, then `post_import`<br/><sub>Only with posting turned on; you approve it in a separate window</sub> |

## How it works

```mermaid
flowchart LR
  subgraph pc["Your PC"]
    tally[("TallyPrime<br/>your books")]
    bridge["ComplyEaze Bridge"]
    claude["Claude Desktop"]
    log[["Receipt log<br/>a receipt for each call, no figures"]]
    ok{{"Your approval window<br/>only if posting is on"}}
  end
  ai["Your AI provider<br/>for Claude, Anthropic"]
  tally <-->|"localhost only"| bridge
  bridge <-->|"a question, then what it read"| claude
  claude <-->|"the chat, including what Bridge read"| ai
  bridge -.->|"every call"| log
  bridge -.->|"a post waits here"| ok
  ok -.->|"only what you approve"| tally
```

**What it does not do.** The Tally path uploads nothing to ComplyEaze: nothing in it sends your books to a server of
ours. Bridge is not a Tally replacement, a reporting suite or a filing tool, and it has not been run in MCP clients
other than Claude Desktop.

## Trust at a glance

| Question | Answer |
| --- | --- |
| What leaves your PC? | Everything Claude reads through Bridge goes to your AI provider, amounts included. That includes company, party and ledger names, dates, narrations, references and GSTINs, and PAN and bank details when it reads ledger details. The **Response redaction** setting can shorten party and ledger names, bank account numbers and address lines, or drop narrations. It never hides amounts, company names, PAN, GSTIN, IFSC or a bank statement's last four account digits. [The full list](./docs/security-and-privacy.md). |
| What does Bridge itself connect to? | The only network client in its own code is the Tally transport, and it accepts only a loopback address on this computer; a port you forward (as Mac Step 0 does) follows your forward. We found nothing that sends to ComplyEaze. No network capture of the running extension has been done. |
| What needs your click? | Each post to Tally, and each new ledger or stock item, waits for your approval in a separate ComplyEaze Bridge window. No Bridge tool lets the assistant approve it. There is no undo. |
| What is recorded? | Every tool call, whether it succeeds or is refused, adds a receipt to a log on your PC: the tool, the company, counts and fingerprints, and the last 32 requests sent to Tally (kind, size, outcome, time). It holds no values from your books. |
| What is off until you turn it on? | Posting is off by default in a new install, and the tools that change Tally are then left out of the tool list Claude sees, not just refused. Creating ledgers and stock items is a second setting, also off, that works only with posting on. An update can keep an older setting, so [check it after updating](./docs/agent/INSTALL.md#remove-or-update-it). |
| What must you do first? | Tick the Terms of Use in the extension's settings. Until you do, every tool refuses. |

> [!IMPORTANT]
> Bridge is still being developed and a release may contain errors. Try it on a test company first, and keep current
> backups.

## Install

You need a Windows PC (x64) or a Mac with an Apple chip, TallyPrime on that same computer, and the Claude Desktop
program (Claude in a web browser will not work). On Windows you also need Microsoft's Visual C++ Redistributable (x64).

On a Mac, do [Step 0](./docs/agent/INSTALL.md#step-0-mac-only-let-the-mac-reach-tally) first: Tally runs in Windows and needs its port forwarded to the Mac.

1. **Turn on Tally's gateway.** In TallyPrime press **F1**, then **Settings**, **Connectivity**, **Client/Server
   configuration**. Set **TallyPrime acts as** to **Both**, note the **Port** (usually 9000), save with **Ctrl+A** and
   restart Tally. Open `http://localhost:9000/status` in a browser: a short line about Tally means it worked.
2. **Download** the `.mcpb` file for your computer from the [Download page](https://bridge.complyeaze.com/download.html).
3. **Add it to Claude Desktop.** **Settings**, **Extensions**, **Advanced settings**, **Install Extension…**, choose the
   file, click **Install**, then **Install** again in the small box.
4. **Fill in the settings and restart.** Tick the Terms of Use, type your Tally port, leave the rest as they are and
   click **Save**. Quit Claude Desktop fully (closing the window is not enough) and open it again.
5. **Ask.** In a new chat type "Which company is open in Tally?" and click **Allow once**.

With the gateway on, Tally may also answer other computers on your network. Read the caution in
[Step 1 of the install guide](./docs/agent/INSTALL.md#step-1-let-tally-answer-on-your-computer) before you turn it on.

<details>
<summary>Education mode, updating, and if something goes wrong</summary>

- **TallyPrime Education mode** refuses many reads, and accepts only some dates in others.
  [The details](./docs/agent/README.md#not-in-the-latest-release-in-full).
- **Updating.** Bridge does not update itself: look for a newer version on the
  [releases page](https://github.com/ComplyEaze/bridge/releases), and see
  [how to update](./docs/agent/INSTALL.md#remove-or-update-it).
- **If something goes wrong,** the [install guide](./docs/agent/INSTALL.md) covers each step in full, with what to do
  when a check fails. IT staff can [check the download](./docs/agent/INSTALL.md#for-it-staff).

</details>

## Tools in release 0.9.0

**At a glance, release 0.9.0.** The reads you will use most are `list_companies`, `trial_balance`, `outstandings`,
`ledger_movement`, `vouchers` and `profit_and_loss`. Every tool that release 0.9.0 installs, and the limits of each,
is in [the agent guide](./docs/agent/README.md#tools-at-a-glance).

<details>
<summary>All 42 tools (35 shown by default)</summary>

This table lists all 42 tools in release 0.9.0, from the tool list in its source. Claude sees 35 of them by default.
The other 7 appear only when you turn on the setting named in the last column.

| Tool | What it does | Reads or writes | Shown by default |
| --- | --- | --- | --- |
| `acknowledge_post_review` | After a post whose ledger now points to a different master, asks you in its own window to record that you reviewed it | Writes a file on your PC | No: needs posting on |
| `audit_test_run` | One tax-audit test on the books for a period in 2025-26; today only the cash share of receipts and payments against the s.44AB(a) limit. Books only, not a tax opinion | Reads | No: needs its own setting on |
| `balance_sheet` | The Balance Sheet for a date range, by primary group. Partly: a book with stock items is read only when Tally's own closing stock closes every gap | Reads | Yes |
| `build_import_xml` | Checks a Journal, Payment, Receipt or Contra batch (with posting on, also one GST Sales invoice, sales Credit Note, Debit Note or GST Purchase) against the book and writes an import file | Writes a file on your PC | Yes |
| `cash_flow` | Tally's own Cash Flow for whole months, returned only when its net total matches the trial balance. Not a cash flow statement under AS 3 | Reads | Yes |
| `company_features` | Whether the company has cost centres, GST and batch-wise stock turned on, and its currency symbol | Reads | Yes |
| `egress_log` | Bridge's own receipts of its tool calls, with no figures, from this PC | Reads | Yes |
| `gst_by_counter_ledger` | For a period, the GST the books record, totalled per purchase, expense or fixed-asset ledger. Books only, not a return figure | Reads | Yes |
| `gst_status` | Tally's own GSTR-1 status of each voucher of one type, for up to 93 days, with no amounts | Reads | Yes |
| `gst_uncertain_vouchers` | The vouchers of one type that Tally marks Uncertain in its GSTR-1, for up to 93 days | Reads | Yes |
| `ledger_masters` | Ledgers with their opening balances; optionally GSTIN, PAN and other party details | Reads | Yes |
| `ledger_movement` | One ledger's opening, debits, credits and closing for a period | Reads | Yes |
| `list_companies` | The companies open in TallyPrime. Start here | Reads | Yes |
| `local_data_report` | What Bridge keeps on this PC | Reads | Yes |
| `masters` | Voucher types, godowns, units, stock groups, stock items, cost centres, cost categories or account groups | Reads | Yes |
| `month_register` | Tally's own month-wise Sales or Purchase Register for whole months, as Tally prints it; not tied to the vouchers | Reads | Yes |
| `negative_ledgers` | Tally's own Negative Ledgers list for a period | Reads | Yes |
| `negative_stock` | Tally's own Negative Stock list for a period | Reads | Yes |
| `outstandings` | Receivables and payables with ageing, the top parties and the open bills | Reads | Yes |
| `parse_bank_statement` | Reads a password-protected SBI, HDFC, Union Bank of India or Bank of Baroda PDF statement and proposes Payment, Receipt and Contra vouchers. Not yet run on a real bank statement | Writes a file on your PC | Yes |
| `parse_bank_statement_csv` | Reads a bank's own CSV statement export, in the one layout measured, and proposes Payment and Receipt vouchers | Writes a file on your PC | Yes |
| `post_import` | Posts one saved voucher, GST Sales invoice, Credit Note, Debit Note or GST Purchase, or a saved batch of 2 to 50 vouchers, after you approve it in a separate window, then reads it back | Writes to Tally, after your approval | No: needs posting on |
| `post_ledger_creates` | Creates the prepared ledgers in Tally after you approve them in a separate window | Writes to Tally, after your approval | No: needs posting and creating ledgers and stock items on |
| `post_stock_item` | Creates the prepared stock item in Tally after you approve it in a separate window | Writes to Tally, after your approval | No: needs posting and creating ledgers and stock items on |
| `prepare_ledger_creates` | Prepares one new ledger, or 2 to 10 together, checking the names against the book. Sends nothing to Tally | Writes a file on your PC | No: needs posting and creating ledgers and stock items on |
| `prepare_stock_item` | Prepares one new stock item, copied from an existing one. Sends nothing to Tally | Writes a file on your PC | No: needs posting and creating ledgers and stock items on |
| `profit_and_loss` | The Profit and Loss for a date range, by primary group. Partly: a book with stock items is read only when Tally's own closing stock closes every gap | Reads | Yes |
| `purchase_register` | Purchase and Debit Note vouchers that touch a Duties & Taxes ledger, as the books record them. Not a GST return | Reads | Yes |
| `read_evidence` | Bridge's own record of its recent reads, as fingerprints, with no figures, from this PC | Reads | Yes |
| `sales_register` | Sales and Credit Note vouchers that touch a Duties & Taxes ledger, as the books record them. Not a GST return | Reads | Yes |
| `statement_tie_out` | Whether the bank ledger stands where a parsed bank statement says it stood at the statement's start and end | Reads | Yes |
| `stock_by_batch` | Tally's own Stock Query for up to 20 items: the quantity in each godown and batch | Reads | Yes |
| `stock_by_godown` | Closing stock by godown at a month's last day, from Tally's own Godown Summary | Reads | Yes |
| `stock_summary` | The closing stock value of each item at a month's last day. Small books only | Reads | Yes |
| `tally_status` | Whether TallyPrime's gateway answers, and which companies are loaded | Reads | Yes |
| `trial_balance` | The ledger-wise Trial Balance for a date range | Reads | Yes |
| `validate_masters` | Checks ledger names against the book before you build an import file: which exist, and which are near-misses | Reads | Yes |
| `verify_import` | Reads back a batch you imported into TallyPrime yourself, and saves proof files | Writes a file on your PC | Yes |
| `voucher_presence` | Which proposed vouchers are already in the book | Reads | Yes |
| `voucher_read_cost` | Before a `vouchers`, `ledger_movement` or `verify_import` call, the most slow counting reads it will make | Reads | Yes |
| `voucher_schema` | The voucher-file format Bridge accepts, without asking TallyPrime | Reads | Yes |
| `vouchers` | The vouchers in a period: search by number, reference, narration or amount, or totals by ledger, month, voucher type or group | Reads | Yes |

"Reads" means the tool changes nothing in Tally and makes no file you act on; every call still leaves a receipt. "Writes a file on your PC" means a
file in Bridge's own folder on this computer, never in Tally. Tools added in source since 0.9.0: none.

</details>

## Before you turn on posting

Posting lets Claude make an entry in Tally, each only after you approve it: one Journal, Payment, Receipt or Contra, or
a saved batch of up to 50 of them, or one GST Sales invoice for a supply within the company's own state, or one sales
Credit Note or Debit Note against such an invoice, for a customer with no GSTIN in force, or one GST Purchase from a
supplier registered Regular in the company's own state (an invoice, note or Purchase is never in a batch). Two Purchases
built by Bridge have been posted on a real Tally, to synthetic companies from source builds. On a small book the call
after the approval took about a minute, mostly the read that verifies it; on a book at voucher mark 29,901 it took
about three minutes. Each was measured once. A company whose voucher mark is above 30,000 is
refused every Sales invoice, note and Purchase (`invoice_book_too_many_vouchers`); above 25,000 only one Sales invoice
and one Purchase have been posted and verified, on one synthetic company, and no note. The mark counts every voucher
ever saved, edited or deleted in the company, across all its years, so a company can pass it with far fewer vouchers
on hand. Below that, a month of the supplier bill's financial year with more than about 1,000 vouchers is searched for
a copy of the bill under the supplier's own ledger only. A copy can be missed there, for example one under another
ledger, and the approval window says so. The Purchase is still refused when such a month cannot be read that way
either: the answer is too large or too slow, is a failure or fails Bridge's checks, or the supplier's ledger name is
one Bridge cannot send in that read (one with "&", "/", "-" or the word "and" in it, for example). Four known limits remain:

1. There is no undo. A wrong post must be corrected by hand in Tally.
2. A company renamed to, or opened under, the target company's name just after Bridge's last check could still receive
   the voucher, if it has the voucher's ledgers.
3. A ledger renamed and replaced in that same moment could receive the entry, and not every such change is noticed.
4. The approval window covers only ComplyEaze Bridge. Another Tally connector in the same Claude Desktop that can
   change entries can do so without it.

The second setting, **Allow creating ledgers and stock items in Tally (needs voucher posting on)**, creates new
ledgers (one, or 2 to 10 together) and one stock item at a time, copied from an existing one. A create cannot be
undone either: correct it by hand in Tally. This setting has not yet been tried in Claude Desktop.

On Windows the approval window also takes the keyboard, so stop typing in Tally until you have answered it with the
mouse. Batches have two more limits. Read [the limits of posting](./docs/agent/INSTALL.md#the-limits-of-posting)
before you switch the setting on.

## What has been run against a real TallyPrime

Each release package is built and launched, its tool list checked and a synthetic encrypted bank statement parsed,
without Tally. We have not yet run the published 0.8.0 or 0.9.0 file against TallyPrime. The program in the published Windows
0.7.0 file had one read-only run against TallyPrime 7.2 Silver, on one synthetic company, started by our test client
rather than from Claude Desktop. The published 0.6.0 file posted one Contra to a synthetic company on 16 October 2026
([#1780](https://github.com/ComplyEaze/bridge/issues/1780)). The published Mac files of 0.7.0, 0.8.0 and 0.9.0 have
not been run against TallyPrime. On 5 December 2026 a source build posted one Credit Note, one Debit Note and one GST
Purchase built by Bridge to a synthetic company on TallyPrime 7.2 Silver, each read back as verified.
Every run, and what was not run, is in
[the run record](./docs/agent/README.md#what-has-been-run-against-a-real-tallyprime).

## Not in the latest release

- GST returns and GSTR-2B matching; GST or tax entries other than one GST Sales invoice, sales Credit or Debit Note or
  GST Purchase at a time; a Purchase from a supplier outside the company's own state, or a note to a customer with a
  GSTIN
- Tally's Funds Flow and Ratio Analysis reports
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
current development source is version `0.9.0` under Apache-2.0.
