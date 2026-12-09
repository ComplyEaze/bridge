# G: a busy-month Purchase on BRIDGE CORPUS DENSE (lab PC, 2026-12-07 to 2026-12-09)

Result: **every EXPECT of G3 to G7 met; DENSE restored, mend byte-equal to m0.**
- G3: the planted copy of the supplier bill was refused as `purchase_supplier_bill_possibly_booked`, detail "Purchase No. PU/25-26/0101 dated 20250915". No file was written.
- G4: the clean bill was admitted. It carried one batch, `voucher_count` 1, total debit 210 and total credit 210. All 12 months, 2025-04 to 2026-03, were read by the supplier's ledger only, and the warning for that was present.
- G5: one approval window was answered Yes. Two `post_import` calls were made (of at most four) and ended `posted_verified`, created 1, V 29,901 to 29,902. `verify_import` returned `posted_verified`.
- G6: the same bill under PU/25-26/0002 was refused as possibly booked, detail "Purchase No. PU/25-26/0001 dated 20260331".
- G7: m2 read V 29,902 and M 336. The Day Book shows both Purchases.
- G9: the restore from `bk-g` came back to 20 files, all hash-equal. mend is byte-equal to m0.

This file replaces the held state that commit 110022f35 recorded. G was not restarted from G0. It ran on from the CGST form that had been held open, as described under "Hold and resume".

## Calls (one line per call, from the client logs)
| label | tool | seconds | isError | state / code | `evidence.duration_ms` | local bytes | local sha256 |
|---|---|---:|---|---|---:|---:|---|
| s0/001-vtypes | masters | 0.710 | False | observed | 642 | 29612 | 769e624467e0402aac955f808f85edf271bc8c9ef6f7a44b81cc93b2b68623fa |
| s0/002-purchase-gst | ledger_masters | 1.751 | False | evidence complete | 1708 | 9845 | c452cd4bb1e26874e27e8eac37a45037dcbb87493059263e6fd31009d2c8f9cf |
| s0/003-creditors-gst | ledger_masters | 1.806 | False | evidence complete | 1728 | 9985 | 42d7571921a4b236fcd74f7488a40491b0792478471dc3e9c8e90e2b579ba78c |
| s0/004-taxes-gst | ledger_masters | 1.792 | False | evidence complete | 1719 | 10316 | bf26cbe1fda3ee1fdf1580e797bb1109ffd2b60f7a4238ed9ba18174654870be |
| s1/001-build-dup (G3) | build_import_xml | 71.866 | False | refused: `invoice_not_admitted`; `purchase_supplier_bill_possibly_booked` | 71765 | 3952 | 1a73c255b176fef2ae60daa78b6b85d7c66ff6979eb2f7f55e6caeca1a8d321c |
| s1/002-build-clean (G4) | build_import_xml | 60.767 | False | admitted, no refusal; batch `bridge-8849254d-b1b8-41ea-a2e7-25448d7515d8` | 60706 | 11189 | 799978f6428d60550c783e11c41474fd7fa8e402787907c544bd03baea8e0222 |
| s1/003-post-1 (G5) | post_import | 65.762 | False | approval `pending`; dispatch `not_dispatched`; `attempt_recorded` false | 65682 | 1781 | deb54f12836657372e8b5555ef9439a5b3ac7ca4c62de3dcbb4e5824e108a6f7 |
| s1/004-post-2 (G5) | post_import | 178.886 | False | `posted_verified`; created 1, errors 0, `last_vch_id` 29902 | 178852 | 12082 | 2779cf9006088f7b42c6225871006d7344e16e1e442e81ba38706a70c62fd787 |
| s1/005-verify (G5) | verify_import | 37.598 | False | `posted_verified`; confirmed 1 of 1 | 37533 | 11573 | b4cdf5efe72fa9a32625ef6173148e88a5485838c341e9bced2b26134b24747d |
| s1/006-build-again (G6) | build_import_xml | 51.109 | False | refused: `invoice_not_admitted`; `purchase_supplier_bill_possibly_booked` | 51067 | 3951 | 35d815b5d66ce3c3c24fb3431b42ed15416b5ebfd3cc68f4ef062947950f179b |

Local bytes and sha256 are those of the answer files on the lab PC, before redaction. `redactions.txt` lists the committed copies.

About the call times:
- The seconds are whole-call times. Each call is many sends to Tally.
- Bridge's transport gives up a single send at 20 s. None of the codes that would show such a send appeared: no failed read, no `supplier_bills_month_too_slow`, no `import_dispatch_outcome_unknown`, no `invoice_readback_failed`.
- Single sends were not timed one by one.

Sessions:
- s0: posting off, data folder `data-g`. Server pid 19512, exit 0. `launch-env.json` sha256 f271833a46c28a0899d1e63b6f7eeb8d0a388d80e01f89d3f6de5af8f89e02ab.
- s1: `BRIDGE_AGENT_ENABLE_WRITES=true`, data folder `data-g`. Server pid 14912, exit 0. `launch-env.json` sha256 8e3ce17ef79da4015114b8f1e7312340287bb6bb69be92363e021f1e7b6037a4.
- Both ran exe sha256 b4d83304bade62349d70a0885366fc596e324e10c2b10f461074a82b2fc12ab3, server 0.9.0.

## Steps
**G0 and G1 (2026-12-07):**
- Row start 03:53:31Z.
- DENSE loaded alone; m0 byte-equal to R2's m0.
- Backup `bk-g` at 03:54:57Z: 20 files, 151,994,880 B, differing=0.
- m0b byte-equal to m0.

**G1b (2026-12-07, as R2.2b):**
- The registration was altered: State Rajasthan, type Regular, GSTIN/UIN 08ZZZZZ0000Z1ZQ, effective 1-Apr-25.
- Tally renamed the master "Rajasthan Registration".
- mkc read M=330.

**G2 (masters), all saved by Ctrl+A or Accept with no other prompt:**
- `BRIDGE Purchase Manual`:
  - Purchase;
  - manual numbering;
  - Prevent creating duplicate Voucher Nos. Yes.
- `BRIDGE CGST 2.5%`:
  - Duties & Taxes, GST, CGST;
  - Percentage of calculation 2.50 %;
  - Rounding Not Applicable.
- `BRIDGE SGST 2.5%`:
  - Duties & Taxes, GST, SGST/UTGST;
  - 2.50 %;
  - Rounding Not Applicable.
- `BRIDGE Purchase Svc 5%`:
  - Purchase Accounts;
  - GST applicability Applicable;
  - SAC 998313, description "Lab service";
  - Taxable, GST Rate 5 %;
  - Type of Supply Services.
- `BRIDGE Supplier RJ2`:
  - Sundry Creditors;
  - bill-by-bill No;
  - State Rajasthan, Country India;
  - Regular, GSTIN 08ZZZZZ0000Z3ZO.
- mk1: V=29,900, M=336.
- Each rate field was read at native pixels before saving. A 5 has a flat top bar flush with its left stroke; small zooms show it as a 6.
- Before s1 each rate was read again in Alter at full resolution: CGST 2.50 %, SGST 2.50 %, Purchase Svc 5 %. Each form was left by Ctrl+Q.

**G2b (s0, posting off):**
- `BRIDGE Purchase Manual`: parent Purchase, manual series, duplicates prevented.
- `BRIDGE Purchase Svc 5%`:
  - parent Purchase Accounts;
  - GST "Specify Details Here", Taxable;
  - IGST 5, CGST 2.50, SGST/UTGST 2.50, from 20250401;
  - HSN/SAC is not in the answer (recorded absent).
- `BRIDGE CGST 2.5%` and `BRIDGE SGST 2.5%`: duty heads `cgst` and `sgst_utgst` recognized. Their percentage is not in the answer (recorded absent).
- `BRIDGE Supplier RJ2`:
  - parent Sundry Creditors;
  - registration Regular 08ZZZZZ0000Z3ZO from 20250401, `in_force`;
  - state null (absent);
  - bill-wise flag absent.

**G3a (the planted copy, keyed on screen):**
- Vouchers, F9, `BRIDGE Purchase Manual`.
- Date 15-9-2025; No. PU/25-26/0101.
- Supplier Invoice No. SB/2526/0101, dated 12-9-2025. No "used earlier" prompt appeared.
- Party `BRIDGE Supplier RJ2`.
- Two sub-forms then came up, with no message on either:
  - Receipt Details: Receipt Note No(s), Receipt Doc No., Carrier Name/Agent, Bill of Lading/LR-RR No., Date, Motor Vehicle No. All empty; passed with Enter on each.
  - Party Details: filled from the ledger, with GSTIN 08ZZZZZ0000Z3ZO and Place of Supply Rajasthan. Passed with Enter; nothing edited.
- Lines:
  - `BRIDGE Purchase Svc 5%` 100.
  - `BRIDGE CGST 2.5%` and `BRIDGE SGST 2.5%`: each filled by Tally at 2.50 %, amount 2.50. The sheet allows this.
  - Total 105.00.
  - No bill-wise screen; narration empty.
- Accept ? Yes; the save took about 8 s.
- mk2: V=29,901, M=336, byte-equal to R2 run 3's m2-3. mk2b, taken after the Alter reads, is byte-equal to mk2.
- Deviation, recorded as given: "G3a deviation, on the recorded word of 9 Dec: the Receipt Details sub-form appeared after the party; passed empty. The sheet did not name it."

**G3 (s1/001):**
- Refused with `purchase_supplier_bill_possibly_booked`, the only refusal. Detail "Purchase No. PU/25-26/0101 dated 20250915". No batch id; "No file was written".
- `data-g` had no imports folder before or after the call (count 0 and 0). An empty `agent-import-admission.lock` appeared.

**G4 (s1/002):**
- Batch `bridge-8849254d-b1b8-41ea-a2e7-25448d7515d8`, `voucher_count` 1, total debit 210, total credit 210.
- `supplier_bill_ledger_only_months`: 12 months, 2025-04 to 2026-03.
- `verification_preflight` `current_window_readable`, 82 source rows.
- The warning list carries "Supplier bill checked by the supplier's ledger only in some months." in full, after four general import warnings and the bill-wise check.
- The saved file: 2031 B, sha256 d1e7428c36fe323b20d506b475f401909001946f117712bde0cb7d7186c30708, equal to the answer's sha256. It carries VOUCHERNUMBER PU/25-26/0001, REFERENCE SB/2526/0777, REFERENCEDATE 20260330 and PLACEOFSUPPLY Rajasthan, and no BILLALLOCATIONS.LIST.

**G5 (approval window, `box/g5-post1-box.txt`):**
- `post_import` 1 was sent at 06:32:29Z. The window was seen at 06:33:34.956Z: title "ComplyEaze Bridge — post this voucher?", topmost, above Tally.
- Its text was compared line by line with the build, and every line was equal:
  - type and date: `BRIDGE Purchase Manual`, 31-Mar-2026, number PU/25-26/0001;
  - supplier: `BRIDGE Supplier RJ2`, Regular, 08ZZZZZ0000Z3ZO, Place of supply Rajasthan;
  - "Bill allocation: none (supplier not bill-wise)";
  - lines: Dr 200.00 Purchase Svc 5%, Dr 5.00 CGST, Dr 5.00 SGST, Cr 210.00 Supplier RJ2; totals 210 and 210;
  - the batch id, and the supplier bill "SB/2526/0777" dated 30-Mar-2026.
- The checked line, word for word: "12 mo. by supplier ledger only, may miss copies of this bill."
- Yes was clicked at 06:33:45.544Z, 10.6 s after the window was seen.
- Post 1 answer: approval `pending`, `dialog_remaining_s` 118, `retry_after_s` 15, `not_dispatched`, `attempt_recorded` false.
- Post 2 answer: `posted_verified`.
  - Counters: created 1; altered, cancelled, deleted, errors, exceptions and ignored 0; `line_error_count` 0.
  - `alter_id_delta` 29,901 to 29,902; `post_location` `target_only`.
  - Voucher PU/25-26/0001, alter id 29,902; HSN 998313 resolved from the ledger.
  - 12 ledger-only months again.
- No further post was made after the dispatch.
- `verify_import`: `posted_verified`, confirmed 1 of 1, every not-confirmed count 0.

**G6 (s1/006):**
- Refused with `purchase_supplier_bill_possibly_booked`, the only refusal. Detail "Purchase No. PU/25-26/0001 dated 20260331". No batch id.
- The imports folder held 12 files before and after the call; none was written after 06:37:51Z.
- s1 ended with exit 0.

**G7 (display only):**
- m2: V=29,902, M=336.
- Day Book for 31-Mar-26, last row: `BRIDGE Supplier RJ2`, `BRIDGE Purchase Manual`, PU/25-26/0001, credit 210.00.
- Day Book for 15-Sep-25, last row: `BRIDGE Supplier RJ2`, `BRIDGE Purchase Manual`, PU/25-26/0101, credit 105.00.
- Both Day Book changes of date, and the G3a voucher date, moved Tally's current date. Each time it was set back at the Gateway to 31-3-2026.

**G9 (restore):**
- After keying: 21 files, 152,132,608 B, 14 not equal to `bk-g`.
- The extra `Index.1800` (0 B) went to the Recycle Bin.
- Restored: 20 files, 151,994,880 B, not-equal=0.
- DENSE loaded alone; folder count=23. mend at 06:42:52Z is byte-equal to m0.
- Shut, one Enter checked by zoom. Select Company with no company loaded; folder count=20.
- Row end 06:43:16Z (`procs.txt`):
  - no `bridge_mcp.exe`;
  - `bridge.exe` 16736 untouched;
  - tally.exe 20428 alone on port 9001, 0 connections;
  - `claude_desktop_config.json` absent at both paths.

## Hold and resume
- 2026-12-07: G was held at the CGST "Percentage of calculation" field, because the owner could not key at that time.
- 2026-12-08 13:24Z: with a new screen grant, the form was found changed while held. The field read 2.50 % and the form's Accept ? box was up. Nothing was pressed.
- The owner's answer, word for word: "Typed it, carry on". G ran on from that form.
- The SGST rate and the Purchase Svc rate were typed by the owner. Their answers, word for word: "Typed 2.5, Enter" and "Typed 5, Enter".
- 2026-12-09 06:39:48Z, the owner's word, quoted as written: "you've all of my approvals and authorisation to fully usetally howevere needed don't ask me to continously do thingsmanually, this creates frixtion".

## A slip at G9 (recorded in full)
1. The first Shut Enter on DENSE did not show a change within 3 s, so after bringing Tally to the front a second Enter was pressed.
2. The first Enter had already shut DENSE. The second landed on Select Company and loaded another company, which is not a lab book. Its name is not recorded here.
3. While it was loaded, no request went to port 9001 and Bridge was not started. One screenshot of its Gateway was taken before it was recognised; that screenshot is not kept.
4. On the owner's word of 06:39:48Z it was shut at once: Ctrl+F3, the list showed only that company, Enter. It was loaded for about 30 s, and nothing was keyed in it beyond the shut.
5. Loading and shutting may have touched that company's own state files; they were not looked at.
6. From then on, every shut is followed by a zoom before any further key.

## Marks
| label | V | M | bytes | sha256 |
|---|---:|---:|---:|---|
| m0, m0b, mend | 29,900 | 328 | 3406 | fcc9086dfa112813c447d23e98eb4500c9a1badbe983d3f8d0c0ceff11dc8430 |
| mkc (after G1b) | 29,900 | 330 | 3406 | 64e5cb4371a075705f7b67d323290f5d432e4e90045dd6476addc315dacc1077 |
| mk1 (after G2) | 29,900 | 336 | 3406 | 09b94304160515b227ef994c8d12a8918384bf6188e4dd5a3dd4f6c975a8874e |
| mk2, mk2b (after G3a) | 29,901 | 336 | 3408 | 21c3d94f5e3157291cd143223bc443dead5ee53f010eeb9741e1055c84881907 |
| m2 (after the post) | 29,902 | 336 | 3408 | c283e177c9ea173fca00b70cac7a7fb7372ec0b46ba110d4ebc12617fb5d3867 |

## Screens (kept on the lab PC)
| name | bytes | sha256 |
|---|---:|---|
| g0-registration-look.jpg | 133851 | 99022b0b48f1fd05b1bf26fc1287bfbbc580ec67832cca481c674ebf3e1305c2 |
| g1b-registration-before-save.jpg | 132454 | 78514c726bc158d54a3d2f17da31b7b872daba421ff90026be57ab02a0b4550e |
| g2-vtype-before-save.jpg | 136585 | 4a83e653a517bff86d6081e419cda64d37611d36f7e37f3a939ba6cdba1bd936 |
| g2-cgst-pct-before-owner.jpg | 123863 | 1d71f090ae7e53b7b5b8062e16d200652b399a3985796cbf8da90bc689646d3e |
| g2-cgst-found-filled-accept.jpg | 112254 | f3d15ba9adb4212dbb8d000625d9cc02a6a41e6892e4e6d8dd267233337d9154 |
| g2-cgst-found-filled-zoom.jpg | 13796 | 668cd2a56a4bd9197e03f012d7aa3947e01c51aa17d779d8fdb44a996571f65f |
| g2-cgst-pct-native-x6.png | 5890 | 4879628c6ae132658157b65784472192dff2c336ea3521ed1eccb847cf8813b6 |
| g2-cgst-name-native-x6.png | 18015 | 4e25680173728e020b50fad4eec611e4c958b0f65cfadde24c0f944d07701db1 |
| g2-cgst-obdate-native-x6.png | 12216 | 6ca6a6026b5f257c21dc4e4bf8a6926fe39f0ef3ac736b83f270251568a19a53 |
| g2-sgst-pct-before-owner.jpg | 88767 | 04a7536441db3a366bfdeb6c29ca9810815ab77d78bb982ea291075e27b78506 |
| g2-sgst-pct-native-x5.png | 8438 | d40aab84d137100f7e192882e2af3ee75497525d11f227567fcd841811fe5903 |
| g2-sgst-before-save.jpg | 87527 | a5a8462fde22517af95a049bcf7cadc924b6be1760e70ba33afefc9e92817fa9 |
| g2-psvc-rate-before-owner.jpg | 96648 | ef6928d9c05ae0113f190d9189ee88f95faa220a23999e3aa0dcba7ec1d77983 |
| g2-psvc-rate-native-x5.png | 13436 | 35a29d9039a2818718e09e3d7d5e751ac2abe73cba67b1a5d01978427b3b2dd5 |
| g2-psvc-before-save.jpg | 95136 | 151986748b713d3ba739dec02693070800acd24748c4bc5b4769583aa424e20b |
| g2-supplier-gstin-native-x5.png | 7972 | 6a51ef93da86d7d17c51b8c8f0cf718742b6bf0402fb4bafee84d9456d597cd2 |
| g2-supplier-before-save.jpg | 90668 | 4096597f17ca419205e3aee692041074855a5ab0620e7a5f627486b78a700105 |
| g3a-receipt-details-screen.jpg | 76092 | 593fb943797827ad9e6069ebf1016a1325f203862c1d5ba93329c245865f956e |
| g3a-after-party-details.jpg | 90364 | 4ba563948ab93563e61d2ff2ccb3fa48aebde8ac9f9b607276f49875b4823936 |
| g3a-before-accept.jpg | 92572 | 1accdad39775dd63d1a5b26b48a2d053a3ea61678eb7fd6704fb2d4a4a328f61 |
| g7-daybook-31mar2026.jpg | 204251 | 94de4c27acbb8c607fec663ff8cdc4792f9bbf54915fbf9c59d93ae7ed458b8b |
| g7-daybook-15sep2025.jpg | 202735 | 938145a34bd0415168a9d80b4cd8bc1b9d8698ff3c507f782b0e0aaff02f98bf |

The `data-g` folder (egress log, the import file, its proofs) stays on the lab PC and is not committed. The import file is named here by its sha256 only.

## Checked, assumed, not checked
- Checked:
  - every call's answer by its saved sha256, and the client log's sha256 for each;
  - every refusal code and detail, against the answer files;
  - the saved import file's bill fields, against the file itself;
  - the approval window's text, against the build;
  - every mark by sha256;
  - the restore by per-file hashes against `bk-g`;
  - mend against m0, byte for byte;
  - each rate field by native-pixel reads, both before saving and in Alter.
- Assumed:
  - that the Day Book's last row on each date is the only Purchase of that supplier on that date (only the last screen of each date was looked at);
  - that the Receipt Details and Party Details sub-forms, passed with nothing edited, wrote nothing beyond the voucher. mk2 shows one voucher and no new master.
- Not checked:
  - single-send times inside each call;
  - whether the supplier-ledger read returned every voucher of the ledger (the answer says this is not checked);
  - the other company's state files after the slip at G9.

## Sources of reported figures
- From the answer files: every code, detail, count, batch id, month list, counter and `duration_ms`.
- From the marks files: every V and M figure.
- From the screen: the masters as keyed, the G3a voucher, the approval window (also by its own window text), and the Day Book rows.
- From the folder listings: the backup, after-keying and restored counts and hashes.
