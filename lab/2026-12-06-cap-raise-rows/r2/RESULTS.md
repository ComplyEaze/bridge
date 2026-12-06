# R2: a Sales post on BRIDGE CORPUS DENSE (lab PC, 2026-12-06)

Result: **blocked before the post, in two runs; the book was restored after each.**
- Run 1: the build was refused (`invoice_not_admitted`, with `invoice_tax_ledger_rate_mismatch` for both tax ledgers). The sheet did not predict this refusal.
- Run 2: in TallyPrime's "Percentage of calculation" field on the new CGST ledger, the 5 key entered 6. So the amended tax ledgers could not be keyed.
- Nothing was posted. R2 and G are held for the owner at the lab PC.

**Cap finding (run 1):** cap admitted 29900 at build; post not reached.
- The voucher-number cap is applied in `size_gate`, before the ledger listing is read.
- So the build reaching the tax-ledger check means DENSE's voucher mark of 29,900 passed the raised cap.
- It was not refused `invoice_book_too_many_vouchers`.

Build: B0's `bridge_mcp.exe`, sha256 `b4d83304bade62349d70a0885366fc596e324e10c2b10f461074a82b2fc12ab3` (`../b0/exe-SHA256.txt`), server `bridge-tally` 0.9.0. Driven over MCP stdio by the lab client script. s1 and s1b ran with posting off; s2 ran with `BRIDGE_AGENT_ENABLE_WRITES=true`.

Book: BRIDGE CORPUS DENSE, GUID `d45bc1b0-e5e3-4261-b3b2-cce3915f42d3`, TallyPrime 7.2 Silver (tally.exe FileVersion 1.1.7.2), loaded alone. Tally's date: Tuesday 31-Mar-2026; period 1-Apr-25 to 31-Mar-26. PC clock 2026-12-06T14:15:54+05:30. Kit `M-marks.xml` and `timed.py` sha256 equal to the readback-timing kit.

## Calls (one line per call, from the client logs)
| label | tool | seconds | isError | state / code | local bytes | local sha256 |
|---|---|---:|---|---|---:|---|
| s1/001-companies | list_companies | 0.309 | False | complete | 1570 | 5fdf4ff56d87b31b51d8e7daec694b3cd40e11b107714da6cccb28930021bde0 |
| s1/002-vtypes | masters | 1.080 | False | observed | 28943 | b52496b043377d223574e7b4bb02be3db2f0c0f27adf91326d7d01133444ac1e |
| s1/003-sales | ledger_masters | 1.724 | False | complete | 4184 | 0545c23628fffd9a9dcc0284e885f74d7f7d6aa80b2557251523634024d169ea |
| s1/004-debtors | ledger_masters | 1.842 | False | complete | 206747 | 162c07c08654857a184afdd8d35fc72eba356b8bb3523166a8128bedb8d48d83 |
| s1/005-taxes | ledger_masters | 1.543 | False | complete | 2534 | bd7710523ddd44f9ec9c2ebd349f3819b6197d83ea94ccfb8a3ed6c608cad7c6 |
| s1b/001-vtypes | masters | 0.736 | False | observed | 29601 | 9b7f4fec0577efceac7dcf0a58af7c23db00c005d780fb8ffdc31ead981227c8 |
| s1b/002-sales | ledger_masters | 1.736 | False | complete | 5860 | 1fc956340c87aecb83dc59d8bfbb13ac5694a2074faf60fe84d7de4768412438 |
| s1b/003-debtors | ledger_masters | 1.944 | False | complete | 206991 | 40657bd0b98b0691ff15272f9c18e88fac36f476a86759b4a200292d5ced47a4 |
| s1b/004-taxes | ledger_masters | 1.669 | False | complete | 6206 | 12f170b7d94f98e08dad6eb8f8677269d0d2712ad57283516a5b6a7b0961fd17 |
| s2/001-build-si | build_import_xml | 30.714 | False | refused: `invoice_not_admitted`; `invoice_tax_ledger_rate_mismatch` BRIDGE CGST 2.5%, `invoice_tax_ledger_rate_mismatch` BRIDGE SGST 2.5% | 2888 | 9e7b5c5890cf285944179f9a9d086e20d50ad066ea894fbd263d8bf0da630578 |

- "local" figures are the answers as the client saved them. The committed copies have the company number replaced by `[redacted]` (see "Files changed for publication").
- No `post_import` and no `verify_import` were called.
- s2 wrote no import file: `data-r2` holds no import.
- Every session exited with code 0: s1 pid 9500, s1b pid 19724, s2 pid 12452.

## Run 1
**R2.0 (row start, 08:45:48Z, `procs.txt`):**
- no `bridge_mcp.exe` running;
- `bridge.exe` pid 16736 running, left untouched;
- one tally.exe (pid 20428) listening on 9001, with no connection;
- `claude_desktop_config.json` absent at both the Roaming path and the MSIX path.

**R2.1:**
- DENSE loaded alone, folder count=23.
- m0 at 08:46:45Z: 3,406 B, sha256 `fcc9086dfa112813c447d23e98eb4500c9a1badbe983d3f8d0c0ceff11dc8430`, V=29,900, M=328.
- F11 company features: GST Yes; Set/Alter Company GST Rate No.
- One GST registration master, "Registration", read as:
  - status Active; State Not Applicable; type Regular; Assessee of Other Territory No;
  - GSTIN/UIN empty; GSTR-1 Monthly; GST Username empty; Mode of Filing Not Applicable;
  - e-Way Bill applicable Yes, from 1-Apr-25, intrastate Yes; e-Invoicing No.
  - Left with Ctrl+Q; nothing saved.
- The sheet covered none of the registration cases found, so this step stopped. m0c was byte-equal to m0.
- On the recorded word, three fields of this master were altered (R2.2b below).

**s1 (posting off):**
- 24 voucher types; `Sales` automatic (`auto_retain`), duplicates not prevented.
- Sales Accounts: 1 ledger (DN Sales).
- Sundry Debtors: total=120, first page=114.
- Duties & Taxes: none.
- DN Sales and DN Party 001: no GST registration entries; duty head `not_tax_ledger`. The bill-wise flag is not in the answer (absent).

**R2.2 backup (`bk-r2-copy.txt`):** DENSE shut, folder count=20. Whole-folder copy: 20 files, 151,994,880 B, differing=0. DENSE reloaded; m0b byte-equal to m0.

**R2.2b (registration change):** fields before and after.
| field | before | after |
|---|---|---|
| State | Not Applicable | Rajasthan |
| GSTIN/UIN | (empty) | 08ZZZZZ0000Z1ZQ |
| Applicable from | (none asked) | Tally asked "Effective Date for revised GST details"; typed 1-4-2025; "New Effective Date 1-Apr-25" |

- The GSTIN was accepted on Enter with no check-character message.
- Every other field stayed as read in R2.1. F11 was not touched.
- Ctrl+A saved with no prompt, and Tally renamed the master "Rajasthan Registration".
- mkc: V=29,900, M=330, sha256 `64e5cb4371a075705f7b67d323290f5d432e4e90045dd6476addc315dacc1077`.

**R2.3 masters keyed (each saved by Ctrl+A with no "Accept ?" prompt):**
- `BRIDGE Sales Manual`: Sales, Manual numbering, Prevent duplicates Yes.
- `BRIDGE CGST 2.5%`: Duties & Taxes, GST, CGST. Percentage of calculation left at 0 % and Rounding method blank, as Tally filled them; the sheet's first table did not set them.
- `BRIDGE SGST 2.5%`: the same with SGST/UTGST.
- `BRIDGE Sales Svc 5%`: Sales Accounts; GST Applicable; SAC 998313 with description "Lab service"; GST Rate Details "Specify Details Here", Taxable, GST rate as keyed, Services.
  - **The rate is unverified (5 or 6).** The 5 key later proved to enter 6 in a percentage field (run 2), and neither the screen at the resolution kept nor the s1b answer settles it.
- `BRIDGE Walk-in`: Sundry Debtors; bill-by-bill No; State Rajasthan; Unregistered/Consumer; no GSTIN.
- Escape on two blank follow-on forms asked "Quit ? Yes or No"; answered y (empty form, nothing saved).
- mk1: V=29,900, M=336, sha256 `09b94304160515b227ef994c8d12a8918384bf6188e4dd5a3dd4f6c975a8874e`.

**s1b (posting off):**
- 25 voucher types; `BRIDGE Sales Manual` Sales class, series manual, duplicates prevented.
- Sales Accounts: 2 ledgers.
- Sundry Debtors: total=121; `BRIDGE Walk-in` Unregistered/Consumer, gstin null, applicable_from 20250401.
- Duties & Taxes: 2 ledgers, duty heads `cgst` and `sgst_utgst`.
- The bill-wise flag, the SAC and the tax ledgers' rate and rounding are not in the answers (absent).

**s2 (writes on): `build_import_xml` with the R2.4 voucher (`s2/inbox/001-build-si.json`).**
- Refused in 30.714 s; the evidence `duration_ms` is 30673.
- The refusal is `invoice_tax_ledger_rate_mismatch` for both tax ledgers. The build checks that a tax ledger's own percentage is half the sales rate, its rounding is Not Applicable with limit 0, and its GST rows carry no rate.
- No file was written. This refusal is not in the sheet's list, so the run stopped.

**R2.7 restore (`restore-after-keying.txt`, `restore-restored.txt`):**
- DENSE shut. After keying: 21 files, 8 not equal to the copy.
- The copy was put back; the extra file `TUPDATE.TSF` went to the Recycle Bin. Restored: 20 files, not-equal=0.
- DENSE reloaded, folder count=23. mend at 09:02:06Z byte-equal to m0.
- Shut; Select Company with no company loaded; folder count=20.
- Row end (09:02:39Z): no `bridge_mcp.exe`; `bridge.exe` 16736 running, untouched; config absent at both paths.

## Run 2 (on the amended table: tax ledgers at 2.5, rounding Not Applicable, limit 0, no own GST rate)
- Row start (09:03:25Z): no `bridge_mcp.exe`; `bridge.exe` 16736 running, untouched; config absent at both paths.
- Backup bk-r2b (`bk-r2b-copy.txt`): 20 files, 151,994,880 B, differing=0. DENSE loaded alone, folder count=23; m0-2 byte-equal to m0.
- R2.2b re-applied exactly as in run 1. The GSTIN was accepted, "New Effective Date 1-Apr-25" shown, Ctrl+A saved with no prompt, and the master was renamed "Rajasthan Registration".
- `BRIDGE Sales Manual` keyed and saved as in run 1.
- `BRIDGE CGST 2.5%`: Duties & Taxes, GST, CGST. In "Percentage of calculation" the 5 key entered 6 every time:

| what was keyed | what the field showed |
|---|---|
| 2 . 5, then Enter | 2.60 % |
| 2, period, 5 (one key at a time) | 2.6 |
| 5 | 6 |
| then 6 | 66 |
| 5, 4, 3 | 643 |
| numpad 2, numpad decimal, numpad 5 (Windows virtual keys, NumLock on) | 2.6 |

- In the same sitting the 5 key gave 5 in the ledger's Name field ("BRIDGE CGST 2.5%") and in R2.2b's date (2025).
- The lab's rule is that text not typed into a field ends the step. So no further key went into the field, and the form was left with Ctrl+Q unsaved, with no prompt.
- One bounded numpad try was allowed and failed. No other input method was tried.
- The SGST, sales and Walk-in ledgers were not keyed. No session ran in run 2.

**Restore (`restore-2-after-keying.txt`, `restore-2-restored.txt`):**
- DENSE shut. After keying: 21 files, 8 not equal to bk-r2b.
- Put back; extra `TUPDATE.TSF` to the Recycle Bin. Restored: 20 files, not-equal=0.
- DENSE reloaded, folder count=23. mend-2 at 09:12:06Z byte-equal to m0.
- Shut; Select Company with no company loaded; folder count=20.
- Row end (09:12:23Z): no `bridge_mcp.exe`; `bridge.exe` 16736 running, untouched; config absent at both paths; port 9001 with no connection.

## Marks
| label | V | M | bytes | sha256 |
|---|---:|---:|---:|---|
| m0, m0c, m0b, mend, m0-2, mend-2 | 29,900 | 328 | 3406 | fcc9086dfa112813c447d23e98eb4500c9a1badbe983d3f8d0c0ceff11dc8430 |
| mkc (after R2.2b) | 29,900 | 330 | 3406 | 64e5cb4371a075705f7b67d323290f5d432e4e90045dd6476addc315dacc1077 |
| mk1 (after R2.3) | 29,900 | 336 | 3406 | 09b94304160515b227ef994c8d12a8918384bf6188e4dd5a3dd4f6c975a8874e |

m2 was not taken (no post).

## Screens (kept on the lab PC)
| name | bytes | sha256 |
|---|---:|---|
| r20-gateway.jpg | 54772 | 04ab819fcc40daa0c1740183c0c51896526e220d8dd1d730817657a533029d0c |
| r21-f11-features.jpg | 75831 | da5986c6216b0dc4ee5773c75961187dd46a8f3e7f1da0164e88905bf843b4d3 |
| r21-gst-registration-list.jpg | 46134 | 7f7a1ffa432a3f82a20aa2f8d056f8cb5e9375311320c6209c4fbe05014fab72 |
| r21-gst-registration.jpg | 38293 | a1cf4982afbfaf3f60ca7863d5dc0ab2ab1abdd28936e5af115e943f7a6d93e8 |
| r22b-registration-before-save.jpg | 35930 | 3d07805e645db43e38dff645235fcea2680e596fbc2be2416cb9e9609845f63e |
| r22b-after-save-list.jpg | 46338 | e4105ebb07f58591c1c71e1225b3d440792d9142f63d45461a40cc4f1c2eb4e5 |
| r23-vtype-before-save.jpg | 58287 | a754a533d8424c1dbe5f10067abaf179ce78a8fe3cddfe33d818b615884ef349 |
| r23-vtype-detail.jpg | 40304 | beec229c9a0152fa5f83108eb56cb88eeb8c0d7c6cbe0a850b8754fb83a7a292 |
| r23-cgst-before-save.jpg | 21873 | a02079647b9cdbd0ebcc5618582965266a37c4e5dfa60f0421bd26b4a59a12f8 |
| r23-sgst-before-save.jpg | 22286 | fd4262cd7dd5e2996dbed3654f6b0ca5520730be0b6534e84cee585805bc4122 |
| r23-sales-svc-before-save.jpg | 56710 | 336e6f4109d81261360f269c8288f83c8e837788625eea6126f1d4e798f46b56 |
| r23-walkin-before-save.jpg | 52513 | 47d63d23e0b411bc2582e1985388c9bab20ce7aeb67f15425b9b468076990a9b |
| r27-select-company.jpg | 46064 | a2fe6acbe2f812668f74e2777273cd1715f05ee606e19638d89dec24bf6f94a2 |
| r22b-2-registration-before-save.jpg | 35928 | 382df23452569fe50e755d86c33102694d1c3fb5f63e110aa173a389478c9838 |
| r23-2-vtype-before-save.jpg | 141199 | 30b7685459783a8334e4cb72bb50fff92c1944bf13c7c35092e21f59263b713a |
| r23-2-cgst-pct-260.jpg | 129913 | eb808b36986a1ac299766a6cba16542e0847af24ac3206e34ecf419f6ff07ae1 |
| r23-2-cgst-pct-stop.jpg | 122441 | d8130c10667671e325103c3cae68f0343646b95abb13242d713dd6fb0735e3d0 |
| r23-2-cgst-numpad-try.jpg | 122399 | 1963619d1fd331e405946fb7eda6dced2bdfad27d8fb269a104709c9f5cdca2f |

## Files changed for publication
The company number is replaced by `[redacted]` (two places per answer), and local paths by `<row>`. The client logs' `saved_sha256` and `launch-env.json sha256` name the local files below.

| file | local bytes | local sha256 | committed bytes | committed sha256 |
|---|---:|---|---:|---|
| s1/launch-env.json | 161 | a462b6de430f0477daf293cb4e234d04dbbac5afb8a4fd4577181d806846f286 | 142 | c282e41cc101e80f1ef520ca900efc28240b2d8b5b8e9244a21c6c23e986e0b9 |
| s1/answers/001-companies.json | 1570 | 5fdf4ff56d87b31b51d8e7daec694b3cd40e11b107714da6cccb28930021bde0 | 1578 | eee2a5e782958cb7b72256293dd94e0922b787a522a4c5a0730c419f074e76b9 |
| s1/answers/002-vtypes.json | 28943 | b52496b043377d223574e7b4bb02be3db2f0c0f27adf91326d7d01133444ac1e | 28951 | 680e5a044a36204468b644c10abfa1d9319706247354d65a9358a66b7a30d93b |
| s1/answers/003-sales.json | 4184 | 0545c23628fffd9a9dcc0284e885f74d7f7d6aa80b2557251523634024d169ea | 4192 | daf04757e037880aa72a3c9bf75c328c18efdc16f8e330c94ed94c055f08a118 |
| s1/answers/004-debtors.json | 206747 | 162c07c08654857a184afdd8d35fc72eba356b8bb3523166a8128bedb8d48d83 | 206755 | 86df9ad7799fb252604fd18f81e0aaac51941ddaf03d6a440da0955bd62786bc |
| s1/answers/005-taxes.json | 2534 | bd7710523ddd44f9ec9c2ebd349f3819b6197d83ea94ccfb8a3ed6c608cad7c6 | 2542 | 020e717cc4d892bb0738a703ca18269ee1dd51a3496b1747544ea80475e49e25 |
| s1/first-try/client-stdout.txt | 257 | ca7e0ec14fde2d5e3a97332b7504639d17fd80af8c37e896869b070d37a05365 | 217 | 5a8e4a0a18409ac6b3a80569d0574156619c84d878fb3f026f30899a0be5d05d |
| s1b/launch-env.json | 161 | a462b6de430f0477daf293cb4e234d04dbbac5afb8a4fd4577181d806846f286 | 142 | c282e41cc101e80f1ef520ca900efc28240b2d8b5b8e9244a21c6c23e986e0b9 |
| s1b/answers/001-vtypes.json | 29601 | 9b7f4fec0577efceac7dcf0a58af7c23db00c005d780fb8ffdc31ead981227c8 | 29609 | b1d9999635134c2bf2664dd344b7c921def9f005a2299ccf2538a4fc047fb448 |
| s1b/answers/002-sales.json | 5860 | 1fc956340c87aecb83dc59d8bfbb13ac5694a2074faf60fe84d7de4768412438 | 5868 | 4548c92ffc2b1d8d78433486ab76cdae6c11960685bd10cc7cd9c1794eafd5d2 |
| s1b/answers/003-debtors.json | 206991 | 40657bd0b98b0691ff15272f9c18e88fac36f476a86759b4a200292d5ced47a4 | 206999 | 7801b7569b027726fe8230e126e2c0e1397586579e4c85b85592ae92d0d44845 |
| s1b/answers/004-taxes.json | 6206 | 12f170b7d94f98e08dad6eb8f8677269d0d2712ad57283516a5b6a7b0961fd17 | 6214 | 3c429ccb263d2c2e697588173bad11e995a6dec20f2f545761e7a40579653b16 |
| s2/launch-env.json | 199 | d6bd352018f3fc10a8a380e294c362ad4615701efdc9863b25fae741d087455f | 180 | 794e6d97e5051782cc057a90a792534adffa64ed9cedbf2f8293b0a0c47da0ae |
| s2/answers/001-build-si.json | 2888 | 9e7b5c5890cf285944179f9a9d086e20d50ad066ea894fbd263d8bf0da630578 | 2896 | 50580b010a7545650d26fe38bf68042bb669ae4cfe64fb386d5e6dcfd1e4d3f9 |

Text files are committed with LF line ends (the repository sets `eol=lf`). The local copies of the procs, backup, restore and marks-log files and of the first-try output have CRLF ends and differ from the committed ones in line ends only.

`s1/first-try/` is a first client start at 08:51Z that stopped in the client before any launch, because `launch-env.json` was missing.

## Checked, assumed, not checked
- Checked:
  - every mark, backup and restore by sha256;
  - mend and mend-2 byte-equal to m0;
  - every session exit code;
  - the refusal codes as given;
  - the field values in run 2 by zoomed screen reads before and after Enter;
  - that s2 wrote no import file.
- Checked in the build's source (`src-tauri/src/agent_import_invoice.rs` at 8aab0c8c3): the build's judge calls `size_gate` as its step "0. Refuse a book whose vouchers are too many", before "1. The compliance listing".
- Assumed: that the build ran that order in s2. The answer names only the tax-ledger refusals, and no build log was kept.
- Not checked:
  - the run-1 sales ledger's GST rate (5 or 6);
  - why the 5 key enters 6 in that field (keyboard, IME or Tally);
  - the post, the approval window, `verify_import`, m2 and the Day Book.
