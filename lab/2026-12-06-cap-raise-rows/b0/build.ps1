$ErrorActionPreference = 'Continue'
$env:RUSTFLAGS = '-C target-feature=+crt-static'
$env:PERL = '<perl>'
$env:CARGO_TARGET_DIR = '<target>'
Set-Location '<worktree>'
$t0 = Get-Date
"start $((Get-Date).ToUniversalTime().ToString('o'))" | Out-File -Encoding utf8 '<row>\b0\build-times.txt'
cmd /c "cargo build --locked --release --manifest-path src-tauri/Cargo.toml --bin bridge_mcp > <build log> 2>&1"
$rc = $LASTEXITCODE
$t1 = Get-Date
"end $($t1.ToUniversalTime().ToString('o')) rc $rc wall_s $([math]::Round(($t1-$t0).TotalSeconds,1))" | Out-File -Append -Encoding utf8 '<row>\b0\build-times.txt'
