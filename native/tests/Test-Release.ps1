#requires -Version 7.4
# Local counterpart of the Windows release job. Never start the registered tray.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$repo = (Resolve-Path "$PSScriptRoot/../..").Path
$manifest = "$repo/native/Cargo.toml"
cargo build --offline --locked --release --manifest-path $manifest
cargo test --offline --locked --release --manifest-path $manifest tray::tests
$box = [IO.Directory]::CreateTempSubdirectory('samarchy-').FullName
Push-Location $box
try {
    $child = @{
        SAMARCHY_TEST = '1'; SAMARCHY_TEST_HISTORY = '1'
        SAMARCHY_BASELINE = "$box/baseline.json"; SAMARCHY_SCREENSHOT = $null
        USERPROFILE = "$box/Home"; LOCALAPPDATA = "$box/Local"; APPDATA = "$box/Roaming"
    }
    function Run-App($exe, $flags) {
        $p = Start-Process -FilePath $exe -ArgumentList $flags -Environment $child -PassThru
        # Freshly copied unsigned exes can sit in Defender scans for minutes.
        if (!$p.WaitForExit(300000)) { $p.Kill(); $p.WaitForExit(); throw "Timeout: $flags" }
        if ($p.ExitCode -ne 0) { throw "$flags failed: $($p.ExitCode)" }
    }
    git -C $repo archive --prefix=Samarchy/ --output="$box/files.tar" HEAD picker themes templates icons LICENSE README.md CHANGELOG.md VERSION
    tar -xf files.tar
    $tag = 'v' + (Get-Content Samarchy/VERSION -Raw).Trim()
    Set-Content Samarchy/VERSION $tag -NoNewline
    New-Item -ItemType Directory Samarchy/dist | Out-Null
    Copy-Item "$repo/native/target/release/samarchy.exe" Samarchy/dist/Samarchy.exe
    $hashes = @{}
    $themes = (Resolve-Path Samarchy/themes).Path
    Get-ChildItem $themes -Recurse -File | ForEach-Object {
        $key = [IO.Path]::GetRelativePath($themes, $_.FullName).Replace('\','/')
        $hashes[$key] = (Get-FileHash -LiteralPath $_.FullName).Hash.ToLowerInvariant()
    }
    $hashes | ConvertTo-Json | Set-Content Samarchy/themes/bundled.json
    $zip = 'Samarchy-win-x64.zip'
    Compress-Archive Samarchy $zip
    (Get-FileHash $zip).Hash.ToLowerInvariant() + "  $zip" | Set-Content "$zip.sha256"
    $test = Start-Process cargo -WorkingDirectory $repo -NoNewWindow -PassThru -Wait `
        -Environment @{ SAMARCHY_RELEASE_ZIP = "$box/$zip" } `
        -ArgumentList 'test --offline --locked --release --manifest-path native/Cargo.toml packaged_release_installs_in_sandbox -- --ignored'
    if ($test.ExitCode) { throw 'Packaged upgrade failed' }
    cmd /d /c 'copy /b Samarchy\dist\Samarchy.exe+Samarchy-win-x64.zip Samarchy-Setup.exe'
    $app = "$box/Local/Programs/Samarchy"
    $exe = "$app/dist/Samarchy.exe"
    foreach ($mode in 'fresh','repeat') {
        Run-App "$box/Samarchy-Setup.exe" '--quiet'
        if ((Get-Content "$app/VERSION" -Raw) -ne $tag -or
            (Get-FileHash $exe).Hash -ne (Get-FileHash Samarchy/dist/Samarchy.exe).Hash -or
            (Test-Path "$app/vendor")) { throw "$mode install mismatch" }
    }
    $css = "$box/Home/.glzr/zebar/omarchy/styles.css"
    New-Item -ItemType Directory (Split-Path $css) -Force | Out-Null
    Set-Content $css ':root { --bg: #123456; }'
    $original = (Get-FileHash $css).Hash
    $apply = '--apply -Apps omarchywm'
    Run-App $exe "$apply -Theme nord"
    $nord = (Get-FileHash $css).Hash
    Run-App $exe "$apply -Theme catppuccin-latte"
    if ($original -eq $nord -or (Get-FileHash $css).Hash -in $original,$nord) { throw 'Theme switch failed' }
    Run-App $exe "$apply --undo"
    if ((Get-FileHash $css).Hash -ne $nord) { throw 'Undo failed' }
    Run-App $exe "$apply -Restore"
    if ((Get-FileHash $css).Hash -ne $original) { throw 'Restore failed' }
    $child.SAMARCHY_PANEL = 'manage'
    Run-App $exe '--smoke'
    "Passed: $tag package, update, fresh/repeat setup, vendor-free theme switch, undo, restore and picker"
} finally {
    Pop-Location
    Remove-Item -LiteralPath $box -Recurse -Force
}
