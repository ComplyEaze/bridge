# I: the published 0.9.0 package in Claude Desktop (lab PC, 2026-12-06 and 2026-12-09)

Result: **steps 1 to 4 run, and every digest agrees. Parked before step 5 for the owner's own hands.**

On 2026-12-09 the owner said yes, in the lab's chat, to the download of the five files the sheet names: "Yes to all six". The download and the checks were then run.
- The owner is away this week.
- The install, the restarts, the extension switch and the "Allow once" click are the owner's own acts. No agent may answer a permission prompt.
- So the row is parked after step 4. Steps 5 to 9 wait for the owner at the PC.

## Release (`release-assets-2026-12-09.txt`)
- Read on 2026-12-09 with `gh release view mcp-v0.9.0`, as a read only.
- Eight assets. Each size and GitHub digest is equal to the sheet's table.

## Steps 1 and 2: download and digests (`hashes.txt`)
- `gh release download` at 09:17:26Z fetched the five named files into a new empty folder. The macOS `.mcpb` itself was not fetched.
- `certutil -hashfile … SHA256` was run on each file:

| file | bytes | certutil sha256 | against the sheet |
|---|---:|---|---|
| `bridge-tally-mcp-v0.9.0-windows-x64.mcpb` | 17,295,585 | `8a94c211b1e47eab71e241159ca67a0f973056fdcbf962fb3a60503bc4795e53` | equal |
| `bridge-tally-mcp-v0.9.0-windows-x64.mcpb.sha256` | 107 | `382d7a3df600c99a800e4853e6989fcd435a8e866c484c264cf93dbca8d5a6be` | equal |
| `bridge-tally-mcp-v0.9.0-windows-x64.mcpb.provenance.json` | 352 | `3e9da93fd7acbc96ad94b5ebc055fb9facf1ffa5bcf40912a9cf40952752d72d` | equal |
| `bridge-tally-mcp-v0.9.0-windows-x64.mcpb.smoke.json` | 710 | `e3aa7b6a65cf6831fe876c22e9370c1196ac99610940d5d4f81781361e78b37c` | equal |
| `bridge-tally-mcp-v0.9.0-macos-arm64.mcpb.sha256` | 107 | `bdd193a201d4895d7422411888bb04565438e7011938fb492baabf04fd15e12d` | equal |

The release page was not opened in a browser, so the page's own digests were not read. GitHub's digests come from the `gh` read.

## Step 3: the two `.sha256` files (`sha256-files.txt`)
- Windows: `8a94c211b1e47eab71e241159ca67a0f973056fdcbf962fb3a60503bc4795e53  bridge-tally-mcp-v0.9.0-windows-x64.mcpb`. This equals the table and step 2's hash of the downloaded `.mcpb`.
- macOS: `5afa64579fafd3f3593292e3f55eb65293b1b96bd3eb09f494c19489d7e7f978  bridge-tally-mcp-v0.9.0-macos-arm64.mcpb`. This equals the table.

## Step 4: provenance and smoke (`provenance-smoke.txt`)
- The provenance file has `source_sha` 78ee901db438dc1590a28d002793d309dae547d7, equal to the tag's commit. It also records `channel` preview-unsigned and `signing` unsigned_preview.
- The smoke file holds `binary_sha256` 390562720d9c1fb424f7de3983bf39965a8c4280aaa0fcc8c1377a68129e14da, the exe hash step 7 compares against. Because the smoke file holds it, the `.mcpb` was not opened.
- The smoke file also records server version 0.9.0, a default tool count of 35 and an opt-in tool count of 37.

## State at the park (`i-record.txt`, 06:50:10Z)
- No `bridge_mcp.exe` was running, and tally.exe was alone.
- `claude_desktop_config.json` was **absent** at both the Roaming path and the MSIX path.
- So step 5's "copy aside" has nothing to copy. Step 9.3 is changed on the recorded word of 2026-12-09:
  > "9.3 on the recorded word: config absent before the install, so restore = recycle what the install created; 9.4 EXPECT absent at both paths."
- For step 8, BRIDGE PILOT LAB is loaded alone, read only. Its GUID is not the excluded book's.

## Not done (parked)
- Step 5, the Extensions screenshot.
- Step 6, the install.
- Step 7, the running exe's sha256 against 390562….
- Step 8, `tally_status`.
- Step 9, switch off, quit and put back.

The owner's steps are written for the lab PC, with one-command recorders for steps 7 and 9.

## Checked, assumed, not checked
- Checked: the five files' sha256 with certutil against the sheet; both `.sha256` lines; the provenance commit; the config's absence at both paths.
- Assumed: that GitHub's asset digests, read with `gh`, are what the release page shows.
- Not checked: the exe inside the `.mcpb` (not opened); everything from step 5 on.
