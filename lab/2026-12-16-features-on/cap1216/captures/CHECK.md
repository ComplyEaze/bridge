# cap1216 captures: release check, 2026-12-22

These are nine answers from row cap1216 (`../RESULTS.md`), committed byte for byte. This folder's `.gitattributes` sets `-text`, so git applies no line-ending change. The answers are UTF-16LE with no byte-order mark and CRLF line ends.

The check was run on the lab PC, on the files alone. Nothing was sent to Tally, and no company was loaded.

1. Each file's bytes and sha256 equal the values in `../RESULTS.md`.
2. Each file was parsed whole. These elements were listed: those whose tag is in `cap1216.py`'s `PRIVATE` tuple (`COMPANYNUMBER`, `CMPNUMSTR`, `ADMINEMAILID`, `ACCOUNTID`, `SERIALNUMBER`, `USERACCOUNTIDS.LIST`, `EMAIL`, `PHONENUMBER`), and those whose tag starts with `PERSONRESPONSIBLE`.
3. A file is released only if all of these hold:
   - exactly one element matches;
   - its path is `ENVELOPE/BODY/DESC/CMPINFO/SERIALNUMBER`;
   - its value is `0`.

   `CMPINFO` is Tally's header of counts per master kind, so this `SERIALNUMBER` is a count, not a licence number.
4. The decoded text was searched for each of these, and every count is 0:
   - the book's company number;
   - any e-mail address;
   - the lab PC's Windows user name;
   - the licence serial.

   No answer from this book holds a licence serial value: `SERIALNUMBER` is 0 or empty on every Company read. So the serial was checked through its shape instead. No file holds a run of 10 or more digits.

   C3 and S4 each hold two 9-digit runs, all in `UPDATEDDATETIME`. That is Tally's own value on the row, not a serial.

| file | matched element | value | bytes | sha256 |
|---|---|---|---|---|
| `a-C1.xml` | `ENVELOPE/BODY/DESC/CMPINFO/SERIALNUMBER` | 0 | 5570 | `4a6a51d83f6841fe31ce4ecc0dd750a6b01e765bb82db060c5b2d9743c5d50c4` |
| `a-C2.xml` | `ENVELOPE/BODY/DESC/CMPINFO/SERIALNUMBER` | 0 | 5770 | `95ac49a1ce767055a561b1b44432b09e8fdc18440daf69d1c8e082f80d794460` |
| `a-L1.xml` | `ENVELOPE/BODY/DESC/CMPINFO/SERIALNUMBER` | 0 | 7904 | `24c38c648eea077e59bb5c39f31b18bf35c18fb097157245ac8c837faf2de5f0` |
| `a-L2.xml` | `ENVELOPE/BODY/DESC/CMPINFO/SERIALNUMBER` | 0 | 8906 | `9a4c13ddc10d232bdec187e42aa2237d26e1944a01c107f423c394b264b726f6` |
| `a-S1.xml` | `ENVELOPE/BODY/DESC/CMPINFO/SERIALNUMBER` | 0 | 5694 | `bc2cc4d66b85882c5f0984ef66300658d1be4aa76aab1e37546870af6027c58f` |
| `a-S2.xml` | `ENVELOPE/BODY/DESC/CMPINFO/SERIALNUMBER` | 0 | 6318 | `d0089e1da4fbe58081aa4430f1b19c334d59ea885b1d7a70ebf0dc113e10e727` |
| `a-S3.xml` | `ENVELOPE/BODY/DESC/CMPINFO/SERIALNUMBER` | 0 | 6746 | `a15dd1831b87238fe4adc96cef2641ffaa152ab9e096694bab6a8bcb443107dd` |
| `a-C3.xml` | `ENVELOPE/BODY/DESC/CMPINFO/SERIALNUMBER` | 0 | 14214 | `73f333261ad8167900d024854700019fdfa11b79868f3bb6d231bc90d7ac75fa` |
| `a-S4.xml` | `ENVELOPE/BODY/DESC/CMPINFO/SERIALNUMBER` | 0 | 28748 | `09bb9c7ac8aaffdc3fb8555395d73fad7e72d1bd3e8fc453a03bec6c38ba058b` |

Seven answers stay on the lab PC, as listed in `../RESULTS.md`: `a-00`, `a-M0`, `a-F1`, `a-CO`, `a-M9`, `a-MZ` and `a-L3`.
