# G: a busy-month Purchase on BRIDGE CORPUS DENSE (lab PC, 2026-12-07)

Result: **G0 to G2 partly keyed; held for the owner. DENSE is loaded and NOT yet restored.** The restore from bk-g is pending because the TallyPrime screen grant lapsed.

G was started after R2 run 3, under the same arrangement as run 3: the lab enters every key except the rate fields, which the owner types on their own keyboard.
- It reached G2's first rate field, BRIDGE CGST 2.5%'s "Percentage of calculation".
- There it was held, because the owner could not key it at that time (recorded word, 2026-12-07).
- The restore is then to be done as follows: Ctrl+Q the open form, shut, restore from bk-g, prove mend is byte-equal to m0, and shut again. It waits for a new TallyPrime screen grant, so nothing has been pressed in Tally since the hold.
- The restore proof will come in a later commit. G restarts from G0 when the owner is at the PC.

State at this commit:
- **Saved in DENSE:** G1b (the registration change) and `BRIDGE Purchase Manual`.
- **Open and unsaved:** the `BRIDGE CGST 2.5%` creation form. Its "Percentage of calculation" shows Tally's default 0 %, and nothing has been typed in it.
- **DENSE:** loaded, NOT restored. bk-g, the whole-folder copy taken before any key, is the restore source.

The earlier note in this file (commit d9f90ae61), that G was blocked because "the 5 key enters 6", is withdrawn: see `../r2/RESULTS.md`, "Correction to run 2".

## Steps
**G0 (row start 03:53:31Z, `procs.txt`):**
- no `bridge_mcp.exe`;
- `bridge.exe` 16736 running, untouched;
- one tally.exe (20428) on port 9001, with no connection;
- `claude_desktop_config.json` absent at both the Roaming path and the MSIX path.
- DENSE loaded alone, folder count=23. m0 at 03:54:00Z byte-equal to R2's m0 (3,406 B, `fcc9086d…`).
- Look only: Alter > GST Registration lists one master, "Registration": status Active; State Not Applicable; type Regular; GSTIN/UIN empty; e-Way Bill applicable Yes from 1-Apr-25. Left with Ctrl+Q.

**G1 backup (`bk-g-copy.txt`):**
- DENSE shut; whole-folder copy at 03:54:57Z: 20 files, 151,994,880 B, differing=0.
- DENSE reloaded alone, folder count=23; m0b byte-equal to m0.

**G1b (registration change, as R2.2b, on the recorded word):**
- State Not Applicable → Rajasthan; type Regular kept.
- GSTIN/UIN 08ZZZZZ0000Z1ZQ, typed in two pieces and read by zoom.
- "Effective Date for revised GST details" 1-4-2025; "New Effective Date 1-Apr-25".
- Ctrl+A saved with no prompt; Tally renamed the master "Rajasthan Registration".
- mkc (03:56:44Z): V=29,900, M=330, byte-equal to R2 run 3's mkc-3.

**G2 (masters):**
- `BRIDGE Purchase Manual`: Purchase; abbreviation as Tally filled it; Manual numbering; Prevent creating duplicate Voucher Nos. Yes. Saved by Ctrl+A, no prompt.
- `BRIDGE CGST 2.5%`: Duties & Taxes, GST, CGST. The cursor reached "Percentage of calculation", showing 0 %. **Held here; the form is open and unsaved.**
- Not reached:
  - `BRIDGE SGST 2.5%`, `BRIDGE Purchase Svc 5%`, `BRIDGE Supplier RJ2`;
  - mk1, and every step from G2b on.
- No session ran in G: no read, no build, no post. `data-g` holds nothing.

## Marks
| label | V | M | bytes | sha256 |
|---|---:|---:|---:|---|
| m0, m0b | 29,900 | 328 | 3406 | fcc9086dfa112813c447d23e98eb4500c9a1badbe983d3f8d0c0ceff11dc8430 |
| mkc (after G1b) | 29,900 | 330 | 3406 | 64e5cb4371a075705f7b67d323290f5d432e4e90045dd6476addc315dacc1077 |

No mark was taken after `BRIDGE Purchase Manual`.

## Screens (kept on the lab PC)
| name | bytes | sha256 |
|---|---:|---|
| g0-registration-look.jpg | 133851 | 99022b0b48f1fd05b1bf26fc1287bfbbc580ec67832cca481c674ebf3e1305c2 |
| g1b-registration-before-save.jpg | 132454 | 78514c726bc158d54a3d2f17da31b7b872daba421ff90026be57ab02a0b4550e |
| g2-vtype-before-save.jpg | 136585 | 4a83e653a517bff86d6081e419cda64d37611d36f7e37f3a939ba6cdba1bd936 |
| g2-cgst-pct-before-owner.jpg | 123863 | 1d71f090ae7e53b7b5b8062e16d200652b399a3985796cbf8da90bc689646d3e |

## Checked, assumed, not checked
- Checked:
  - the marks and the backup by sha256;
  - m0 and m0b byte-equal to R2's m0;
  - the registration and voucher-type fields by zoomed screen reads before saving;
  - the row-start record.
- Not checked: everything from G2's tax ledgers on (not reached).
- Not done yet: the restore, mend and the row-end record.

## Sources of reported figures
- From the marks files: every V and M figure.
- From the screen: the registration fields, the voucher-type fields, and the CGST form's state (0 %, untouched).
- From answers: none, because no session ran in G.
