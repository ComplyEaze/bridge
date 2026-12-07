# R2: a Sales post on BRIDGE CORPUS DENSE (lab PC, 2026-12-06 and 2026-12-07)

Result: **posted and verified in run 3; the book was restored after every run.**
- Run 1 (2026-12-06): the build was refused (`invoice_not_admitted`, with `invoice_tax_ledger_rate_mismatch` for both tax ledgers). The sheet did not predict this refusal.
- Run 2 (2026-12-06): stopped at the CGST ledger's "Percentage of calculation" field on a reading of the screen. **Superseded:** that reading was a misread of low-resolution zooms, not a keyboard fault (see "Correction to run 2").
- Run 3 (2026-12-06 to 2026-12-07): the owner keyed the three rate fields on their own keyboard. Every other key was entered by the lab.
  - The build was admitted in 44.142 s.
  - Post 1 returned with the approval pending; nothing was dispatched.
  - The approval window was answered Yes. Post 2 returned `posted_verified` (created 1, errors 0).
  - `verify_import` returned `posted_verified`.
  - The Day Book shows the voucher. DENSE was restored; mend-3 is byte-equal to m0.

**Cap finding:**
- Run 1: cap admitted 29900 at build; post not reached.
  - The voucher-number cap is applied in `size_gate`, before the ledger listing is read.
  - So the build reaching the tax-ledger check means DENSE's voucher mark of 29,900 passed the raised cap.
  - It was not refused `invoice_book_too_many_vouchers`.
- Run 3: the build was admitted on the same book, and post and verify completed. The post's `alter_id_delta` reads before=29,900, after_seen=29,901.

Build: B0's `bridge_mcp.exe`, sha256 `b4d83304bade62349d70a0885366fc596e324e10c2b10f461074a82b2fc12ab3` (`../b0/exe-SHA256.txt`), server `bridge-tally` 0.9.0. It was driven over MCP stdio by the lab client script.
- s1, s1b and s1b-3 ran with posting off.
- s2 and s2b-3 ran with `BRIDGE_AGENT_ENABLE_WRITES=true`.

Book: BRIDGE CORPUS DENSE, GUID `d45bc1b0-e5e3-4261-b3b2-cce3915f42d3`, TallyPrime 7.2 Silver (tally.exe FileVersion 1.1.7.2), loaded alone.
- Tally's date: Tuesday 31-Mar-2026; period 1-Apr-25 to 31-Mar-26.
- PC clock 2026-12-06T14:15:54+05:30.
- The sha256 of the kit files `M-marks.xml` and `timed.py` equals that of the readback-timing kit.

## Correction to run 2 (supersedes the run-2 wording of commit d9f90ae61)
Commit d9f90ae61 says that in the "Percentage of calculation" field "the 5 key entered 6". **That is withdrawn.** It was a misread of low-resolution zooms of the screen, in which Tally's bold 5 reads as 6. It was not a keyboard fault.

Run 3 shows this on the same field and the same PC:
- **The same field, two readings.** The owner typed 2.5 and Enter in BRIDGE CGST 2.5%'s "Percentage of calculation".
  - The lab's screen-tool zooms of that field read 2.50 on one image and 2.60 on others.
  - The owner read 2.50 % on the real screen.
- **Alter at full resolution, before s2b-3:**
  - BRIDGE CGST 2.5%: 2.50 %;
  - BRIDGE SGST 2.5%: 2.50 %;
  - BRIDGE Sales Svc 5%: GST Rate 5 %.
- **The read-back answer** `s1b-3/answers/005-sales-gst.json`: CGST `2.50`, SGST/UTGST `2.50`, IGST `5`.
- **The build** admitted the invoice at those rates, after run 1 had refused at the run-1 rates.

Run 2's key table below is kept as recorded and marked superseded. Its readings came from the same kind of low-resolution zoom.

**Run 1's sales rate:** unverified, most likely 5 (run 2's stop was a misread). The screen kept for run 1 is too coarse to settle it, and run 1's read-back does not return the rate.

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
| s1b-3/001-vtypes | masters | 0.734 | False | evidence complete | 29601 | 76f7657ffafbc32cbca202264cc1e950580bf09292ebfd876f953cbafb8874a1 |
| s1b-3/002-sales | ledger_masters | 1.787 | False | evidence complete | 5860 | b6a24e8cfe7fd48580ec45145f131509993a1877e6608b14608f10fd78e45b2f |
| s1b-3/003-debtors | ledger_masters | 1.890 | False | evidence complete | 206990 | ad02c461f0928a9dfa5060ba11c005562750a160af1a58c8cfc8d1b2268f04d3 |
| s1b-3/004-taxes-gst | ledger_masters | 1.736 | False | evidence complete | 10316 | 74274d742e8980b82ad58631d8fc3910e2d2b6264d1bb3717f48a9ad5583a662 |
| s1b-3/005-sales-gst | ledger_masters | 1.790 | False | evidence complete | 11583 | 683abcf7986104d06a65fb13e3750d83be9477754040418a995895c49abe78e4 |
| s2b-3/001-build-si | build_import_xml | 44.142 | False | admitted, no refusal code; batch `bridge-57567d4b-bf7c-445e-961d-556eb944d34a`, file sha256 `c14e8f0170518c4931bc9c25f68f9e20d65e5197671634a171bb260df8c22a79`, total debit 105, total credit 105 | 9076 | 06b47b74c427d2951aae4f258a40473d7bdf45a20d7ddcc2c54216da993fd90c |
| s2b-3/002-post-si | post_import | 48.911 | False | approval `pending`; dispatch `not_dispatched`; `attempt_recorded` false | 1781 | 889e8cf6edc2f6e84b5a4d191d05be52a5a903d3ac35056b607ba8389e23ce02 |
| s2b-3/003-post-si-go | post_import | 145.017 | False | `posted_verified`; created 1, errors 0, `last_vch_id` 29901 | 12262 | 8f3f3fb3272bb60fd20da76473f8b0c38801266e8e1ac4c23663b54eb0947913 |
| s2b-3/004-verify-si | verify_import | 40.335 | False | `posted_verified`; confirmed 1 | 11753 | f146fe4243374a545a439a3b7518fa9b90f449793975dafe2c2569c5a2ae03df |

- The "local" figures are the answers as the client saved them. In the committed copies the company number is replaced by `[redacted]` and the local paths by `<row>` (see "Files changed for publication").
- Runs 1 and 2 called no `post_import` and no `verify_import`.
- Run 3 used two of its four `post_import` calls.
- Every session exited with code 0: s1 pid 9500, s1b pid 19724, s2 pid 12452, s1b-3 pid 16540, s2b-3 pid 17584.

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
  - **Rate: unverified, most likely 5 (run 2's stop was a misread).**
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

## Run 2 (superseded by run 3; on the amended table: tax ledgers at 2.5, rounding Not Applicable, limit 0, no own GST rate)
- Row start (09:03:25Z): no `bridge_mcp.exe`; `bridge.exe` 16736 running, untouched; config absent at both paths.
- Backup bk-r2b (`bk-r2b-copy.txt`): 20 files, 151,994,880 B, differing=0. DENSE loaded alone, folder count=23; m0-2 byte-equal to m0.
- R2.2b re-applied exactly as in run 1. The GSTIN was accepted, "New Effective Date 1-Apr-25" was shown, Ctrl+A saved with no prompt, and the master was renamed "Rajasthan Registration".
- `BRIDGE Sales Manual` keyed and saved as in run 1.
- `BRIDGE CGST 2.5%`: Duties & Taxes, GST, CGST. What the lab's low-resolution zooms read in "Percentage of calculation" (**superseded: misreads, see "Correction to run 2"**):

| what was keyed | what the zoom read |
|---|---|
| 2 . 5, then Enter | 2.60 % |
| 2, period, 5 (one key at a time) | 2.6 |
| 5 | 6 |
| then 6 | 66 |
| 5, 4, 3 | 643 |
| numpad 2, numpad decimal, numpad 5 (Windows virtual keys, NumLock on) | 2.6 |

- On those readings, the step was ended under the lab's rule on text not typed into a field. The form was left with Ctrl+Q unsaved, with no prompt.
- The SGST, sales and Walk-in ledgers were not keyed. No session ran in run 2.

**Restore (`restore-2-after-keying.txt`, `restore-2-restored.txt`):**
- DENSE shut. After keying: 21 files, 8 not equal to bk-r2b.
- Put back; extra `TUPDATE.TSF` to the Recycle Bin. Restored: 20 files, not-equal=0.
- DENSE reloaded, folder count=23. mend-2 at 09:12:06Z byte-equal to m0.
- Shut; Select Company with no company loaded; folder count=20.
- Row end (09:12:23Z): no `bridge_mcp.exe`; `bridge.exe` 16736 running, untouched; config absent at both paths; port 9001 with no connection.

## Run 3 (the owner keys the three rate fields; 2026-12-06 15:15Z to 2026-12-07 03:52Z)
**Start:**
- Row start (15:15:14Z): no `bridge_mcp.exe`; `bridge.exe` 16736 untouched; config absent at both paths.
- Backup bk-r2c (`bk-r2c-copy.txt`, 15:15:22Z): 20 files, 151,994,880 B, differing=0.
- DENSE loaded alone, folder count=23. m0-3 at 15:15:54Z byte-equal to m0.

**Keying:**
- R2.2b re-applied as in run 1; mkc-3 (15:17:17Z) byte-equal to run 1's mkc (M=330).
- `BRIDGE Sales Manual` saved as in run 1.
- `BRIDGE CGST 2.5%`: Duties & Taxes, GST, CGST.
  - The owner typed 2.5 and Enter on their own keyboard.
  - The owner read 2.50 % on the screen, while the lab's zooms read 2.50 on one image and 2.60 on others.
  - Rounding method Not Applicable. No rounding-limit field shows once Not Applicable is chosen. No own GST rate.
  - Ctrl+A, no prompt.
- `BRIDGE SGST 2.5%`: the same with SGST/UTGST. The owner typed 2.5 and read 2.50 %, and the full screenshot also reads 2.50 %. Ctrl+A, no prompt.
- `BRIDGE Sales Svc 5%`: Sales Accounts; GST Applicable; SAC 998313, "Lab service"; Specify Details Here, Taxable. The owner typed 5 in GST Rate and read 5 %; Services. Ctrl+A, no prompt.
- `BRIDGE Walk-in` as in run 1. Ctrl+A, no prompt.
- mk1-3 (03:38:28Z) byte-equal to run 1's mk1 (M=336).

**Alter check at full resolution before s2b-3:**
- CGST: 2.50 %, Rounding Not Applicable (`r23-3-cgst-alter`).
- SGST: 2.50 %, Rounding Not Applicable (`r23-3-sgst-alter`).
- Sales Svc: GST Rate 5 %, with the window maximized (`r23-3-sales-svc-alter`).
- Each Alter was left by Ctrl+Q. mk1b-3 is byte-equal to mk1-3.

**s1b-3 (posting off, 03:41:47Z):** 5 reads, each isError False, evidence complete.
- `BRIDGE Sales Svc 5%` gst_details (`include_gst_details`): applicable_from 20250401, Taxable, source "Specify Details Here".
  - Rates: CGST `2.50`, SGST/UTGST `2.50`, IGST `5`, Cess absent, State Cess absent.
- `BRIDGE CGST 2.5%`: duty head `cgst`. `BRIDGE SGST 2.5%`: duty head `sgst_utgst`. Each has gst_details entries `[]`, so no own GST rate.
- This read does not return the percentage of calculation or the rounding of a tax ledger. Those came from the screen (Alter, above) only.
- `BRIDGE Walk-in`: Unregistered/Consumer from 20250401.

**s2b-3 (writes on, server pid 17584):**
- `001 build_import_xml` (sent 03:44:53Z): **44.142 s**, evidence `duration_ms` 44096.
  - Admitted, with no refusal code.
  - Batch `bridge-57567d4b-bf7c-445e-961d-556eb944d34a`; file sha256 `c14e8f01…2a79`.
  - Dr 105 / Cr 105; `verification_preflight` `current_window_readable`.
- `002 post_import` (sent 03:46:01Z): **48.911 s**, evidence `duration_ms` 48867.

Post 1 pending, not dispatched.

  The answer carries no reason sentence. Its own fields are `"approval":{"dialog_remaining_s":118,"retry_after_s":15,"state":"pending"}`, `"dispatch":{"resent":false,"state":"not_dispatched"}` and `"attempt_recorded":false`.
- **Approval window** (`box/r2-3-si1-box.txt`, `s2b-3/procs-at-box.txt`):
  - Seen at 03:46:49.998Z, titled "ComplyEaze Bridge — post this voucher?".
  - It was owned by pid 3912, a `bridge_mcp.exe` whose parent is the server 17584, started with the window. That is the server's own dialog process, not a second server.
  - Every line of its text was compared with the build and matched:
    - company, GUID, voucher type `BRIDGE Sales Manual`;
    - 31-Mar-2026, BR/25-26/0001;
    - Walk-in unregistered, place of supply Rajasthan;
    - Dr 105.00 Walk-in; Cr 100.00 Sales Svc 5%, Cr 2.50 CGST, Cr 2.50 SGST;
    - the batch id.
  - Yes was clicked at 03:47:11.477Z, 21.3 s after the window was seen.
- `003 post_import`, same batch (sent 03:47:23Z): **145.017 s**, evidence `duration_ms` 144985.
  - `posted_verified`: created 1, errors 0, `last_vch_id` 29901.
  - `alter_id_delta` before=29,900, after_seen=29,901, delta 1.
- `004 verify_import` (sent 03:50:00Z): **40.335 s**, evidence `duration_ms` 40292. `posted_verified`, confirmed 1.
- The session ended at 03:50:42Z with exit code 0.

**After the post:**
- m2-3 (03:50:49Z): V=29,901, M=336.
- Day Book for 31-Mar-26 (Gateway, K): first row 31-Mar-26, BRIDGE Walk-in, BRIDGE Sales Manual, BR/25-26/0001, Debit 105.00 (`r28-3-daybook`, `r28-3-daybook-row`). The voucher was not opened.

**Restore (`after-keying-3.txt`, `restored-3.txt`, `restore-3-stdout.txt`):**
- DENSE shut. After keying: 21 files, not-equal=14.
- Put back from bk-r2c; extra `Index.1800` to the Recycle Bin. Restored: 20 files, not-equal=0.
- DENSE loaded alone. mend-3 at 03:52:15Z byte-equal to m0. Shut; Select Company with no company loaded.
- Row end (03:52:32Z): no `bridge_mcp.exe`; `bridge.exe` 16736 running, untouched; config absent at both paths; port 9001 with no connection.

## Marks
| label | V | M | bytes | sha256 |
|---|---:|---:|---:|---|
| m0, m0c, m0b, mend, m0-2, mend-2, m0-3, mend-3 | 29,900 | 328 | 3406 | fcc9086dfa112813c447d23e98eb4500c9a1badbe983d3f8d0c0ceff11dc8430 |
| mkc, mkc-3 (after R2.2b) | 29,900 | 330 | 3406 | 64e5cb4371a075705f7b67d323290f5d432e4e90045dd6476addc315dacc1077 |
| mk1, mk1-3, mk1b-3 (after R2.3) | 29,900 | 336 | 3406 | 09b94304160515b227ef994c8d12a8918384bf6188e4dd5a3dd4f6c975a8874e |
| m2-3 (after the post) | 29,901 | 336 | 3408 | 21c3d94f5e3157291cd143223bc443dead5ee53f010eeb9741e1055c84881907 |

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
| r22b-3-registration-before-save.jpg | 129900 | daf90f2278853f64ca152ea88278d265fd1516a983848bd682d6370abac77ddc |
| r23-3-vtype-before-save.jpg | 141223 | c23af8247a835be8978242b748b78ae74919aa0fd78d562baa9ac7ad4202eaae |
| r23-3-cgst-pct-before-owner.jpg | 122438 | 98d7f0a032f91836bd085738471a5a170f2542355c0e73e3260abd7a8a9d1c5a |
| r23-3-cgst-pct-after-owner.jpg | 116070 | 94bdeb261c54bc4ad25bfa850989f47274107707779c7a96721713ce86f3e8e3 |
| r23-3-cgst-before-save.jpg | 123362 | 81a6d888cf00762a7bdaf872c2d82163dc3661ad27cf8a5f9127914e85a51ff1 |
| r23-3-sgst-before-save.jpg | 123964 | 2588ed59151cf8b68f38118f33b58584b3ecb934e05dfd2012e399e3e7b19bfc |
| r23-3-sales-svc-before-save.jpg | 136304 | 1733279b836c4ef03b961401162d8c3cb38660a439a83c82128f9e0466992739 |
| r23-3-walkin-before-save.jpg | 125160 | ddade0fc4e3030f188f2dd265f06cb2adf345f38b230c60de9e7e8bf13a1c3b8 |
| r23-3-cgst-alter.jpg | 125631 | 7d90446b0d719d52686374915932bda98d6014489ae6e0d52833a33a3ae1975f |
| r23-3-sgst-alter.jpg | 126025 | ad400830d6710208b584421fb377850cc09cfd6e294586acd2ecae3108bff91c |
| r23-3-sales-svc-alter.jpg | 118446 | e946e323c6238dcc5c875c4f28128fc88d6c8bb75a663f5800ce2ee6186d6ef3 |
| r28-3-daybook.jpg | 199800 | 33b96a101239d7c6f38c17ff46539eed55b33e9eb695585ef175fef5940617da |
| r28-3-daybook-row.jpg | 37723 | 387ae9a7c1eb492013164d7711c3061bc6ffe96a99767c4a7f3edf1c2709c5d2 |
| box/r2-3-si1-open.png (approval window) | 556519 | c5738917c13160242f0ed1765dec371d6a6023aeeb6ec6d04caecf7ae24770d7 |

## Files changed for publication
The company number is replaced by `[redacted]` in each answer, and in the approval window's text in `box/r2-3-si1-box.txt`. Local paths are replaced by `<row>`. The client logs' `saved_sha256` and `launch-env.json sha256` name the local files below.

| file | local bytes | local sha256 | committed bytes | committed sha256 |
|---|---:|---|---:|---|
| box/r2-3-si1-box.txt | 2794 | 9491919daa2adba2ee7c38cd58f08eb40cf095da1271eda236453eaccd9ca4aa | 2767 | 003731c9933c4c66fae8d4fd8f8957da8861dd383971b940e18ab89ff45271b4 |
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
| s1b-3/launch-env.json | 161 | a462b6de430f0477daf293cb4e234d04dbbac5afb8a4fd4577181d806846f286 | 142 | c282e41cc101e80f1ef520ca900efc28240b2d8b5b8e9244a21c6c23e986e0b9 |
| s1b-3/answers/001-vtypes.json | 29601 | 76f7657ffafbc32cbca202264cc1e950580bf09292ebfd876f953cbafb8874a1 | 29609 | 3dd87264a658af9b97d2eb9a8a7f180ae226ec1a35e313047aae8e29797b63ac |
| s1b-3/answers/002-sales.json | 5860 | b6a24e8cfe7fd48580ec45145f131509993a1877e6608b14608f10fd78e45b2f | 5868 | 7150ccf2af5d60da312a65c02edc3b0b9a982c90f9b99d28a82d41dedd3739b6 |
| s1b-3/answers/003-debtors.json | 206990 | ad02c461f0928a9dfa5060ba11c005562750a160af1a58c8cfc8d1b2268f04d3 | 206998 | 804736833af63c373717deae560385ee4448693dd5398d8ff6d60c50e792f7d1 |
| s1b-3/answers/004-taxes-gst.json | 10316 | 74274d742e8980b82ad58631d8fc3910e2d2b6264d1bb3717f48a9ad5583a662 | 10324 | 560f30fb5fb44ab866bf741a76c8a6e805249f7f2d2888c3efc68ab672e84fa0 |
| s1b-3/answers/005-sales-gst.json | 11583 | 683abcf7986104d06a65fb13e3750d83be9477754040418a995895c49abe78e4 | 11591 | 76e6ed7bf7bed98988fbc636d41e6fcf586c41fd1af1bf61ef07660becc97ebf |
| s2/launch-env.json | 199 | d6bd352018f3fc10a8a380e294c362ad4615701efdc9863b25fae741d087455f | 180 | 794e6d97e5051782cc057a90a792534adffa64ed9cedbf2f8293b0a0c47da0ae |
| s2/answers/001-build-si.json | 2888 | 9e7b5c5890cf285944179f9a9d086e20d50ad066ea894fbd263d8bf0da630578 | 2896 | 50580b010a7545650d26fe38bf68042bb669ae4cfe64fb386d5e6dcfd1e4d3f9 |
| s2b-3/build-summary.txt | 3517 | 854797781902baa4132a905e81aad84b726e86395ed16d584740aa19b78a1f8a | 3500 | 9e76cf8cf2bf5cbc3673d580dd238378dad8a332cabc9f26bdb819c4b20ebe97 |
| s2b-3/launch-env.json | 199 | d6bd352018f3fc10a8a380e294c362ad4615701efdc9863b25fae741d087455f | 180 | 794e6d97e5051782cc057a90a792534adffa64ed9cedbf2f8293b0a0c47da0ae |
| s2b-3/post2-summary.txt | 4017 | 4322b3e4e6db7350dc493e0fe5969c3d2d4cf71844f0f2b1162470173d4ab754 | 4023 | 4dee8eea1f7efb21243f3438f2d5b5a56df678f511dc27377b612d3002983dfa |
| s2b-3/procs-at-box.txt | 314 | 75e5394205fff13f32a3e8ae985c59f9a313d90630acab92f9df2ca429bbd614 | 266 | a707f822eb2fc630b50cd1bd0b05708a4967bd98fec5a7e1e99e5fb756154083 |
| s2b-3/answers/001-build-si.json | 9076 | 06b47b74c427d2951aae4f258a40473d7bdf45a20d7ddcc2c54216da993fd90c | 9042 | c2b0e49b31e3dba9b4bc3a76571d2fee19432d091054a77b98281abc790b7812 |
| s2b-3/answers/003-post-si-go.json | 12262 | 8f3f3fb3272bb60fd20da76473f8b0c38801266e8e1ac4c23663b54eb0947913 | 12278 | bf756801fdb494fcf13b062cc448fecf2f497b71438b15b26c2de85d78fe45a9 |
| s2b-3/answers/004-verify-si.json | 11753 | f146fe4243374a545a439a3b7518fa9b90f449793975dafe2c2569c5a2ae03df | 11769 | c9c7eb498e238c6b51cad4555d39a991fab8836703f92e65045dbbb8b7bc7ff8 |

Text files are committed with LF line ends (the repository sets `eol=lf`). The local copies of the procs, backup, restore and marks-log files, the box text and the summaries have CRLF ends, and differ from the committed ones in line ends only.

`s1/first-try/` is a first client start at 08:51Z that stopped in the client before any launch, because `launch-env.json` was missing.

## Checked, assumed, not checked
- Checked:
  - every mark, backup and restore by sha256;
  - mend, mend-2 and mend-3 byte-equal to m0;
  - every session exit code;
  - the refusal codes as given;
  - run 3's rate fields by the owner's reading of the real screen, by full-resolution Alter screens, and (for the sales ledger) by the s1b-3 answer;
  - the approval window's text against the build, line by line;
  - post 2's and verify's `posted_verified`, and the Day Book row on the screen.
- Checked in the build's source (`src-tauri/src/agent_import_invoice.rs` at 8aab0c8c3): the build's judge calls `size_gate` as its step "0. Refuse a book whose vouchers are too many", before "1. The compliance listing".
- Assumed:
  - that the build ran that order in s2. The answer names only the tax-ledger refusals, and no build log was kept;
  - that run 2's readings were the same misread as run 3's 2.60 zooms. Run 2's own keystrokes were not entered again by the lab's typing tool to compare.
- Not checked:
  - the run-1 sales ledger's GST rate (unverified, most likely 5);
  - the tax ledgers' percentage and rounding by any answer (the read does not return them).

## Sources of reported figures
- From answers: every call's seconds, isError, state and code; the batch id and file sha256; created, errors, `last_vch_id`, `alter_id_delta`; the sales ledger's rates in s1b-3; the duty heads; the Walk-in registration.
- From the marks files: every V and M figure.
- From the screen: the rate fields (2.50 % and 5 % in Alter; the owner's reading while keying); the approval window's text (read as window text by the watcher script, not from pixels); the Day Book row (31-Mar-26, BR/25-26/0001, Debit 105.00).
