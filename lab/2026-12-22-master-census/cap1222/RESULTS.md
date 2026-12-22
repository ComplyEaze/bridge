# cap1222 results, 2026-12-22

Row cap1222 of `../sheet.md` (sheet at aaa66196, sha256 `c9f9ebff663d0512b3228b21bfe1c608122d3afc0efd1267d702ee28eb61feda`), run on the lab PC on 2026-12-22 from 05:19Z to 05:23Z, on the recorded word. TallyPrime 7.2 Silver, licensed, port 9001.

- The only book loaded was `BRIDGE FEATURES LAB` (GUID `97b62ea6-ed02-43ca-939d-64194cff13a8`). It was loaded alone through Select Company, and no other company was loaded.
- All 27 sends were `Export` reads, sent in the sheet's order, each once.
- After MZ the book was shut with Ctrl+F3. It was not deleted.
- Nothing was keyed, imported, altered, backed up or restored.

Kit:
- `cap1222.py`, saved from the sheet's block: 24296 bytes, sha256 `78e18f867e4b3c9be896191db5021e7435d7b87bf56946f37382169e4dd2d49c` (equal to the sheet).
- Python 3.10.11 and curl 8.15.0.
- `make` gave `MAKE OK`.

## Deviations allowed on the recorded word, for this row only

1. **Bridge app left running.** The sheet's "Before 00" rule asks that no program which could send to port 9001 be running. The Bridge app (`bridge.exe`, one process) was running, and it was left untouched. In its place, a check ran before every send (`precheck` lines in `log.txt`) and passed all 27 times:
   - port 9001 showed only Tally's two `LISTENING` rows and 0 `ESTABLISHED`;
   - the set of bridge, kimi and mcp processes equalled the baseline of 22, taken at 2026-12-21T22:17:56Z;
   - the PIDs of `bridge.exe`, `kimi-webbridge.exe` and `tally.exe` did not change.

   The `TIME_WAIT` rows in those checks are this row's own closed curl sends.
2. **A panel and two buttons on the Gateway.** After the load, the Gateway showed two things the sheet does not describe:
   - a "Try Now" panel ("Let AI handle Invoice Entry & PDF Bank statements", 1 of 2, F7: Know More);
   - side buttons "N: Manage Rental License" and "U: Upgrade to Latest Release".

   Neither was a box, prompt or licence screen, and the Gateway menu stayed live. Both were left untouched, and the run went on. A window screenshot after every send showed the Gateway unchanged.

## Answers to the questions

| Question | What this row shows |
|---|---|
| 1. Does a census slice of Godown, Unit, CostCentre and CostCategory return exactly the rows in its AlterID span? | Yes, for each of the four kinds, on this book. x1 `(0, 4000]` returned every row of the whole read. x2 (the span ending at the first row's AlterID) returned that row. x3 (the span starting at it) returned the rows above it, or none. x4 `(400000, 400010]` returned none. All 16 are `EXPECT MET`. Every slice row carries a GUID and a `BRIDGECOMPANYGUID` of this book, and the whole reads' AlterIDs are present, unique and inside `(0, 4000]`. None of the sheet's rule-out conditions occurred. |
| 2. Does the full stock-item read keep whole rows with the span filter added? | Yes. S2 `(210, 213]` is byte-identical to S0 (5694 bytes, the same sha256). S1 `(211, 213]` returned `BFL FINISHED` only, and its row hash equals that row's hash in S0. Both are `EXPECT MET`. |
| 3. Does a named read of cost centres return `ISEMPLOYEEGROUP`? | Yes. In C5 `ISEMPLOYEEGROUP` reads `Yes` on `BFL STAFF` and `No` on `BFL EMPLOYEE ONE`. `FORPAYROLL` reads `Yes` on both. This is the same as in the every-field read of 16 Dec. |

Rows and AlterIDs seen:

| kind | rows | AlterID | `MSTDEPTYPE` |
|---|---|---|---|
| CostCentre | `BFL STAFF`, `BFL EMPLOYEE ONE` | 214, 215 | 32 |
| StockItem | `BFL COMPONENT`, `BFL FINISHED` | 211, 213 | 512 |
| Godown | `Main Location` | 100 | 64 |
| Unit | `Nos` | 210 | 4096 |
| CostCategory | `Primary Cost Category` | 99 | 16 |

The godown, unit and cost-category rows match the sheet's weaker expectations. The `MSTDEPTYPE` values match those seen on the other lab book. Every collection answer also carries `ISMSTDEPTYPE` Yes. No slice's attributes differ from its whole read's, and no `NOTE` was printed.

## Per send

Bytes and sha256 are of the answer file. Times are curl's seconds to first byte and in total. The span is the AlterID span sent, as filled by the script or written in the request. The last column is the `PRIVATE` count.

| ID | sent | span | answer bytes | answer sha256 | ttfb s | total s | VERDICT | rows by tag | container attrs | EXPECT | PRIVATE |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 00 | 05:19:51Z | - | 4012 | `40ffd364f35e109e86733bf73530a21c342c676d30438cff5803e0a8495e168c` | 0.006006 | 0.006441 | ROWS 1 | COMPANY: 1 | - | - | 1 |
| M0 | 05:20:00Z | - | 5740 | `99142b67197c5cbd39f9e9c5d4f6736e8ffa9aad356239fbd150cd2196b5fb7c` | 0.006275 | 0.006690 | ROWS 1 | COMPANY: 1 | - | - | 1 |
| C0 | 05:20:07Z | - | 5570 | `85c76e18c4aa8ddf9cc800205583c02b19e64b49de31dbedce3d7fa589cd9a1c` | 0.003165 | 0.003540 | ROWS 2 | COSTCENTRE: 2 | MSTDEPTYPE: 32 | - | 0 |
| C1 | 05:20:13Z | (0, 4000] | 3994 | `f9525509cac12c0b6b13213e5bb3dca8d3110527e6361971f7957d8552746b67` | 0.005155 | 0.005475 | ROWS 2 | COSTCENTRE: 2 | MSTDEPTYPE: 32 | MET | 0 |
| C2 | 05:20:19Z | (213, 214] | 3490 | `c3e3e8df837b6f2f39b3bf5a4d34bb928b801713ded0211b829e86037de57657` | 0.002999 | 0.003361 | ROWS 1 | COSTCENTRE: 1 | MSTDEPTYPE: 32 | MET | 0 |
| C3 | 05:20:25Z | (214, 4000] | 3504 | `91651cd22a7a317af881f35ccf1beead4fe3afef7355f13ddffcc9ef3f7ee733` | 0.003494 | 0.003784 | ROWS 1 | COSTCENTRE: 1 | MSTDEPTYPE: 32 | MET | 0 |
| C4 | 05:20:30Z | (400000, 400010] | 2996 | `9ec9b8fbbfc810101a9cfe8a4a8b1a82df383be0c678400cf3e5ab82d954909a` | 0.003099 | 0.003422 | EMPTY | - | MSTDEPTYPE: 32 | MET | 0 |
| C5 | 05:20:36Z | - | 6008 | `bc56a6c7ce0b722edf7ec977d767a338e5033ad676c4efb8f7f3f9a51627d58e` | 0.003324 | 0.003656 | ROWS 2 | COSTCENTRE: 2 | MSTDEPTYPE: 32 | MET | 0 |
| S0 | 05:20:41Z | - | 5694 | `7c0979ddd7de1b1e0ccd21bf92dc040971c2760711779eb77cc90a32c623d373` | 0.008641 | 0.009703 | ROWS 2 | STOCKITEM: 2 | MSTDEPTYPE: 512 | - | 0 |
| S1 | 05:20:46Z | (211, 213] | 4346 | `7b1683a3464db2b47b723bfeff7a06feeefdeb03801aa9aafa99d101272905e3` | 0.007674 | 0.008136 | ROWS 1 | STOCKITEM: 1 | MSTDEPTYPE: 512 | MET | 0 |
| S2 | 05:20:52Z | (210, 213] | 5694 | `7c0979ddd7de1b1e0ccd21bf92dc040971c2760711779eb77cc90a32c623d373` | 0.005338 | 0.005837 | ROWS 2 | STOCKITEM: 2 | MSTDEPTYPE: 512 | MET | 0 |
| G0 | 05:20:57Z | - | 4146 | `ffd9debdad2648d2ca38d413e76e88fb9fc6f600409df4d846765efcf860e659` | 0.003609 | 0.003971 | ROWS 1 | GODOWN: 1 | MSTDEPTYPE: 64 | - | 0 |
| G1 | 05:21:02Z | (0, 4000] | 3482 | `c9090a8cd4f0555abdce9f086bf67e8b66f451465fdc210a0e9e03976ada44b6` | 0.003158 | 0.003470 | ROWS 1 | GODOWN: 1 | MSTDEPTYPE: 64 | MET | 0 |
| G2 | 05:21:08Z | (99, 100] | 3482 | `c9090a8cd4f0555abdce9f086bf67e8b66f451465fdc210a0e9e03976ada44b6` | 0.003314 | 0.003527 | ROWS 1 | GODOWN: 1 | MSTDEPTYPE: 64 | MET | 0 |
| G3 | 05:21:14Z | (100, 4000] | 2996 | `d95f449368e585c2864c1810a0e4e62366db53626fcfc75d86bbbeb59e2c11d7` | 0.004654 | 0.004894 | EMPTY | - | MSTDEPTYPE: 64 | MET | 0 |
| G4 | 05:21:19Z | (400000, 400010] | 2996 | `d95f449368e585c2864c1810a0e4e62366db53626fcfc75d86bbbeb59e2c11d7` | 0.003817 | 0.004080 | EMPTY | - | MSTDEPTYPE: 64 | MET | 0 |
| U0 | 05:21:25Z | - | 4040 | `30a427977a9b43e7258f3c6d3f2084e8c9284cc9013b8c69aecc8857668d1c12` | 0.003488 | 0.003795 | ROWS 1 | UNIT: 1 | MSTDEPTYPE: 4096 | - | 0 |
| U1 | 05:21:29Z | (0, 4000] | 3458 | `61c3c3b9c3d78cb0d319bfe29f59703b11971375a4a3e848aebdb839a85ea733` | 0.003211 | 0.003450 | ROWS 1 | UNIT: 1 | MSTDEPTYPE: 4096 | MET | 0 |
| U2 | 05:21:35Z | (209, 210] | 3458 | `61c3c3b9c3d78cb0d319bfe29f59703b11971375a4a3e848aebdb839a85ea733` | 0.003895 | 0.004595 | ROWS 1 | UNIT: 1 | MSTDEPTYPE: 4096 | MET | 0 |
| U3 | 05:21:40Z | (210, 4000] | 3000 | `b5fbda77c4df9513a742a884734cbc565cbce1393b7785f4d9d4de597f1d3a15` | 0.002575 | 0.002795 | EMPTY | - | MSTDEPTYPE: 4096 | MET | 0 |
| U4 | 05:21:45Z | (400000, 400010] | 3000 | `b5fbda77c4df9513a742a884734cbc565cbce1393b7785f4d9d4de597f1d3a15` | 0.002629 | 0.002850 | EMPTY | - | MSTDEPTYPE: 4096 | MET | 0 |
| K0 | 05:21:51Z | - | 4458 | `d36d8d66d441c003d6ef35968ea4773573164ca4087d721fb6add16bab83ed7d` | 0.003051 | 0.003370 | ROWS 1 | COSTCATEGORY: 1 | MSTDEPTYPE: 16 | - | 0 |
| K1 | 05:21:56Z | (0, 4000] | 3522 | `44a35a93d9cd42402b73c7c3e8641887b0b4766e22a77de105b4bf067f43046c` | 0.004587 | 0.004832 | ROWS 1 | COSTCATEGORY: 1 | MSTDEPTYPE: 16 | MET | 0 |
| K2 | 05:22:01Z | (98, 99] | 3522 | `44a35a93d9cd42402b73c7c3e8641887b0b4766e22a77de105b4bf067f43046c` | 0.002914 | 0.003180 | ROWS 1 | COSTCATEGORY: 1 | MSTDEPTYPE: 16 | MET | 0 |
| K3 | 05:22:09Z | (99, 4000] | 2996 | `66a8df95a0caa071c57aa0580bc508bfd31512fb7ab8fd512c4f84022a344ee5` | 0.002780 | 0.003037 | EMPTY | - | MSTDEPTYPE: 16 | MET | 0 |
| K4 | 05:22:16Z | (400000, 400010] | 2996 | `66a8df95a0caa071c57aa0580bc508bfd31512fb7ab8fd512c4f84022a344ee5` | 0.002778 | 0.003005 | EMPTY | - | MSTDEPTYPE: 16 | MET | 0 |
| MZ | 05:22:21Z | - | 5740 | `99142b67197c5cbd39f9e9c5d4f6736e8ffa9aad356239fbd150cd2196b5fb7c` | 0.003900 | 0.004357 | ROWS 1 | COMPANY: 1 | - | - | 1 |

Every send answered with: curl exit 0, HTTP 200, `STATUS` 1, `LINEERROR` 0, `GATE PASS`, stops `[]`, notes `[]`. No `.pending` file was left. Every row `GUID` prefix and every `BRIDGECOMPANYGUID` belongs to this book.

### Marks

| read | NAME | GUID | ALTMSTID | ALTVCHID | LASTVOUCHERDATE |
|---|---|---|---|---|---|
| M0 | BRIDGE FEATURES LAB | `97b62ea6-ed02-43ca-939d-64194cff13a8` | 218 | (empty) | 20250401 |
| MZ | equal to M0 | | | | |

The M0 and MZ answers are byte-identical (5740 bytes, the same sha256), so nothing in the book changed during the run. `ALTMSTID` is 218, as on 16 Dec. The M0 answer's sha256 differs from 16 Dec's at the same byte count; which element differs was not checked.

## Answers kept on the lab PC

`a-00.xml`, `a-M0.xml` and `a-MZ.xml` stay on the lab PC: each counts `PRIVATE` 1, as the sheet expects.

| file | bytes | sha256 |
|---|---|---|
| `a-00.xml` | 4012 | `40ffd364f35e109e86733bf73530a21c342c676d30438cff5803e0a8495e168c` |
| `a-M0.xml` | 5740 | `99142b67197c5cbd39f9e9c5d4f6736e8ffa9aad356239fbd150cd2196b5fb7c` |
| `a-MZ.xml` | 5740 | `99142b67197c5cbd39f9e9c5d4f6736e8ffa9aad356239fbd150cd2196b5fb7c` |

The other 24 answers count `PRIVATE` 0 and are committed. Before the commit, the text of every private element in the three kept answers (one value) was searched for in every file of this tree, as UTF-8 and as UTF-16LE: 0 hits.

## Files

- **`log.txt`:** the baseline and deviation lines, the check before each send, each send line, the shut, and the port 9001 rows after the shut. The script's lines end in CRLF; the lines added by hand end in LF.
- **`r-<ID>.xml`:** the 27 request files (UTF-16LE). M0, MZ and the span reads are as filled by the script.
- **`o-<ID>.txt`:** the 27 count files.
- **`a-<ID>.xml`:** 24 answer files (UTF-16LE), every ID except 00, M0 and MZ.
- **`cap1222.py`:** the script as run.
- **`.gitattributes`:** `* -text`, so every file here is stored byte for byte as on the lab PC.
- **`SHA256.txt`:** the sha256 and bytes of every file in this folder, as committed.

No screenshot is committed. The screenshots stay on the lab PC.

## What this row does not measure

The sheet's own list stands. In short:
- time and size on a large book;
- a slice near its 4,000-row limit;
- the product's own first span `(0, 218]`;
- an empty slice against a company that is not loaded;
- some-but-not-all on a kind with one row (godown, unit and cost category have one row each here);
- rows created, altered or deleted between slices;
- TallyPrime 7.1, Gold, Education mode, a client book, stock groups and voucher types.
