# Row 2026-12-06-readback-timing: invoice read-back timing on BRIDGE CORPUS DENSE, lab run 2026-12-05

Raw requests from the sheet's kit, sent one at a time by `timed.py` (curl.exe, no time limit) to TallyPrime 7.2 Silver on port 9001. No Bridge build; nothing was written. Book: synthetic BRIDGE CORPUS DENSE, GUID d45bc1b0-e5e3-4261-b3b2-cce3915f42d3, loaded alone. Times are curl's, in seconds; "wall" is timed.py's end minus start.

## Sends

| # | label | request | bytes | sha256 | rows | first byte | total | wall | state |
|---|---|---|---|---|---|---|---|---|---|
| 1 | m0 | M-marks.xml | 3,406 | fcc9086dfa112813c447d23e98eb4500c9a1badbe983d3f8d0c0ceff11dc8430 | marks | 0.020 | 0.021 | 0.090 | completed |
| 2 | r3-1a | R3-numbers-month.xml | 6,792,322 | 9262740a99747d24b5dca947cef3e5224160032a15e8ba7be3923a120a40aaa9 | 2,430 | 0.716 | 0.746 | 0.773 | completed |
| 3 | r3-1b | R3-numbers-month.xml | 6,792,322 | 9262740a… (equal) | 2,430 | 0.691 | 0.718 | 0.738 | completed |
| 4 | r1b-1a | R1b-readback-month.xml | 38,012 | d46ed957a14b5d0c0055f9ac82cb937c375b6d1d7fc9628441adf873209e8462 | 1 | 0.338 | 0.338 | 0.372 | completed |
| 5 | r1b-1b | R1b-readback-month.xml | 38,012 | d46ed957… (equal) | 1 | 0.372 | 0.373 | 0.395 | completed |
| 6 | r1a-1a | R1a-readback-year.xml | 38,012 | d46ed957… (equal) | 1 | 3.942 | 3.942 | 3.965 | completed |
| 7 | r1a-1b | R1a-readback-year.xml | 38,012 | d46ed957… (equal) | 1 | 3.754 | 3.754 | 3.981 | completed |
| 8 | r3-2a | R3-numbers-month.xml | 6,792,322 | 9262740a… (equal) | 2,430 | 0.642 | 0.681 | 0.710 | completed |
| 9 | r3-2b | R3-numbers-month.xml | 6,792,322 | 9262740a… (equal) | 2,430 | 0.634 | 0.649 | 0.663 | completed |
| 10 | r1b-2a | R1b-readback-month.xml | 38,012 | d46ed957… (equal) | 1 | 0.359 | 0.360 | 0.394 | completed |
| 11 | r1b-2b | R1b-readback-month.xml | 38,012 | d46ed957… (equal) | 1 | 0.346 | 0.346 | 0.365 | completed |
| 12 | r1a-2a | R1a-readback-year.xml | 38,012 | d46ed957… (equal) | 1 | 4.427 | 4.428 | 4.445 | completed |
| 13 | r1a-2b | R1a-readback-year.xml | 38,012 | d46ed957… (equal) | 1 | 3.905 | 3.906 | 3.927 | completed |
| 14 | mend | M-marks.xml | 3,406 | fcc9086d… (equal to m0) | marks | 0.005 | 0.005 | 0.034 | completed |

Every curl exit was 0 and every HTTP code 200; no `.pending` file was left. The full start and end times are in `run/log-*.txt`; every answer is in `run/` with `run/SHA256.txt`.

The read-back row, in all eight answers: GUID d45bc1b0-e5e3-4261-b3b2-cce3915f42d3-00000001, number 1, date 20250401, type Sales, 2 ledger entries. `PARTYGSTIN` and `CMPGSTIN` are empty in all eight, so every answer is committed and there is no `kept-local.txt`.

## The row

- Marks: m0 and mend byte-equal: GUID d45bc1b0-e5e3-4261-b3b2-cce3915f42d3, ALTVCHID 29900, ALTMSTID 328 (the sheet's EXPECT, and S7's b0).
- Folder: EXPECT 23 with DENSE loaded, counted 23; EXPECT 20 after the shut, counted 20.
- Release and dates: tally.exe FileVersion 1.1.7.2 (TallyPrime 7.2), SILVER, no Education mode; Tally's current date 31-Mar-2026; the book's period 1-Apr-25 to 31-Mar-26; PC clock 2026-12-05T18:46:07+05:30 at step 0.
- Pause: 2026-12-05T13:17:00Z to 2026-12-05T13:19:02Z, nothing sent.
- Counts (`counts/`): every pair byte-equal; R1b and R1a byte-equal in both sets; all four R3 answers byte-equal; all eight read-back answers byte-equal.
- Close: K: Company, SHut, Enter on BRIDGE CORPUS DENSE; Select Company with no company loaded; one tally.exe owns 9001.

## Stops

None. No dialog or prompt, no send over 30 s, no curl failure, every read-back answer held the one expected row, every pair was byte-equal, and mend equals m0.

## Per request

| request | set 1 (a, b) | set 2 (a, b) | largest | set 1 pair | set 2 pair |
|---|---|---|---|---|---|
| R3 number month read, April 2025 | 0.746, 0.718 | 0.681, 0.649 | 0.746 | 1.463 | 1.330 |
| R1b read-back, April 2025 | 0.338, 0.373 | 0.360, 0.346 | 0.373 | 0.711 | 0.706 |
| R1a read-back, FY 2025-26 | 3.942, 3.754 | 4.428, 3.906 | 4.428 | 7.697 | 8.334 |

## Reading (why.md)

This is why.md's case 1: R1a was at most 4.428 s on every send in both sets, under about 10 s, against the transport's 20 s default. The year-wide read-back of voucher 1 fits this book with room. The year costs about ten times the month here (R1a against R1b), but far less than S6's 24.81 s for the year-wide number read.

Per why.md, this row alone does not raise the cap to 29,900: that also needs an invoice posted end to end on a book above 25,000, and DENSE's Sales type (automatic numbering) cannot take one without a master change. Not measured here: a just-posted voucher, a cold read-back, the post itself, other books and PCs.

## Deviations

- `python -I` (Python 3.10.11) in place of `python3 -I`; curl.exe was C:\Windows\System32\curl.exe.
- Set 2's two R3 sends were started back to back without reading the first one's line in between. They ran one after the other (r3-2a ended 13:19:10.110Z, r3-2b started 13:19:10.854Z), and both lines were read before R1b.

## Kept on the lab PC

Two screens, listed in `shots-local.txt` with name, size and sha256.
