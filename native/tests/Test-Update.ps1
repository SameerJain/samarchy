#requires -Version 7.4
# Updates to a release that does not exist yet, before anything is published.
# This PC plays GitHub, so the real apps run their real update.
# Needs the two release zips in the current folder and Samarchy installed by Setup.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if (!$env:GITHUB_ACTIONS) { throw 'This changes the hosts file and the trusted certificates. It only runs on GitHub.' }

$next = 'v999.0.0'
$repo = 'SameerJain/samarchy'
$packages = 'Samarchy', 'OmarchyThemeSystem'
$box = "$env:RUNNER_TEMP\update-test"
$web = "$box\web"
$files = "$web\$repo\releases\download\$next"
$api = "$web\repos\$repo\releases"
New-Item $files, $api -ItemType Directory | Out-Null

# The apps people have now: the newest release, the first 3.x that restarts by itself, and the last 2.x.
$latest = gh release view --repo $repo --json tagName --jq .tagName
$old = [ordered]@{ $latest = 'Samarchy'; 'v3.0.3' = 'Samarchy'; 'v2.1.4' = 'OmarchyThemeSystem' }
foreach ($tag in $old.Keys) {
    New-Item "$box\$tag" -ItemType Directory | Out-Null
    curl.exe -fsSL --retry 5 -o "$box\$tag.zip" "https://github.com/$repo/releases/download/$tag/$($old[$tag])-win-x64.zip"
    tar -xf "$box\$tag.zip" -C "$box\$tag"
}

# The next release is this package with a higher version.
foreach ($name in $packages) {
    $zip = "$files\$name-win-x64.zip"
    Copy-Item "$name-win-x64.zip" $zip
    $archive = [IO.Compression.ZipFile]::Open($zip, 'Update')
    $entry = $archive.Entries | Where-Object { $_.FullName.Replace('\', '/') -eq "$name/VERSION" }
    $path = $entry.FullName
    $entry.Delete()
    $writer = [IO.StreamWriter]::new($archive.CreateEntry($path).Open())
    $writer.Write($next)
    $writer.Dispose()
    $archive.Dispose()
    (Get-FileHash $zip).Hash.ToLower() + "  $name-win-x64.zip" | Set-Content "$zip.sha256"
}
@{
    tag_name = $next
    assets   = @(Get-ChildItem $files | ForEach-Object { @{ name = $_.Name; size = $_.Length } })
} | ConvertTo-Json -Depth 3 | Set-Content "$api\latest"

function Wait-For($what, $seconds, $test) {
    for ($i = 0; $i -lt $seconds; $i++) {
        if (& $test) { return }
        Start-Sleep 1
    }
    throw "Timed out: $what"
}
function Get-Ids { @((Get-Process Samarchy -ErrorAction SilentlyContinue).Id) }
function Stop-Samarchy { Get-Process Samarchy -ErrorAction SilentlyContinue | Stop-Process -PassThru | Wait-Process }
function Get-Version($root) { (Get-Content "$root\VERSION" -Raw).Trim() }

$hosts = "$env:SystemRoot\System32\drivers\etc\hosts"
$before = Get-Content $hosts -Raw
$server = $null
try {
    Push-Location $box
    & "$env:ProgramFiles\Git\usr\bin\openssl.exe" req -x509 -newkey rsa:2048 -nodes -keyout key.pem -out cert.pem -days 2 `
        -subj '/CN=github.com' -addext 'subjectAltName=DNS:github.com,DNS:api.github.com' 2>$null
    $cert = Import-Certificate cert.pem -CertStoreLocation Cert:\LocalMachine\Root
    @'
import http.server, ssl
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.load_cert_chain("cert.pem", "key.pem")
class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args):
        super().__init__(*args, directory="web")
    def do_GET(self):
        # Like GitHub, send 2.x from the repository's old name to the new one.
        if "omarchy-theme-system-windows" not in self.path:
            return super().do_GET()
        self.send_response(301)
        path = self.path.replace("omarchy-theme-system-windows", "samarchy")
        self.send_header("Location", "https://" + self.headers["Host"] + path)
        self.end_headers()
server = http.server.ThreadingHTTPServer(("127.0.0.1", 443), Handler)
server.socket = context.wrap_socket(server.socket, server_side=True)
server.serve_forever()
'@ | Set-Content server.py
    $server = Start-Process python server.py -PassThru -NoNewWindow -RedirectStandardError server.log
    Add-Content $hosts "`n127.0.0.1 github.com api.github.com"
    ipconfig /flushdns | Out-Null
    Wait-For 'the stand-in for GitHub' 30 {
        $PSNativeCommandUseErrorActionPreference = $false
        (curl.exe -fsS "https://api.github.com/repos/$repo/releases/latest" | ConvertFrom-Json).tag_name -eq $next
    }

    foreach ($tag in $old.Keys) {
        $name = $old[$tag]
        $root = "$box\$tag\$name"
        $exe = "$root\dist\$name.exe"
        $new = (Get-FileHash "$env:LOCALAPPDATA\Programs\Samarchy\dist\Samarchy.exe").Hash
        # A theme someone made, and a built-in one they changed.
        Copy-Item "$root\themes\nord" "$root\themes\my-own" -Recurse
        Add-Content "$root\themes\nord\colors.toml" '# mine'
        $run = @{ FilePath = $exe; ArgumentList = '--update'; PassThru = $true; Wait = $true
            Environment = @{ LOCALAPPDATA = "$box\$tag\Local" } }

        # A damaged download must change nothing.
        $sum = "$files\$name-win-x64.zip.sha256"
        $good = Get-Content $sum -Raw
        Set-Content $sum ('0' * 64)
        $hash = (Get-FileHash $exe).Hash
        $p = Start-Process @run
        if ($p.ExitCode -eq 0 -or (Get-Version $root) -ne $tag -or (Get-FileHash $exe).Hash -ne $hash) {
            throw "$tag accepted a damaged update"
        }
        Set-Content $sum $good -NoNewline

        $p = Start-Process @run
        if ($p.ExitCode -ne 0 -or (Get-Version $root) -ne $next) { throw "$tag can't update to this version" }
        if ((Get-FileHash $exe).Hash -ne $new) { throw "$tag says it updated but still has the old app" }
        if (!(Test-Path "$root\themes\my-own\colors.toml") -or
            !(Select-String '# mine' "$root\themes\nord\colors.toml" -Quiet)) { throw "$tag lost someone's theme" }
        "Passed: $tag updates to this version"
    }

    # If this version can't update, no later one can fix it. First the button, then by itself.
    $root = "$env:LOCALAPPDATA\Programs\Samarchy"
    $exe = "$root\dist\Samarchy.exe"
    $settings = "$env:LOCALAPPDATA\Samarchy\app.json"
    $current = Get-Version $root
    Stop-Samarchy
    New-Item (Split-Path $settings) -ItemType Directory -Force | Out-Null
    Set-Content $settings '{"autoUpdate": false}'
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    $ui = [Windows.Automation.AutomationElement]
    function Find-Button($name) {
        $window = Get-Process Samarchy -ErrorAction SilentlyContinue | Where-Object MainWindowTitle -eq 'Samarchy'
        if (!$window) { return }
        $match = [Windows.Automation.PropertyCondition]::new($ui::NameProperty, $name)
        $ui::FromHandle($window.MainWindowHandle).FindFirst('Descendants', $match)
    }
    Start-Process $exe
    Wait-For 'Update found never showed up' 90 { $script:button = Find-Button 'Update found'; $script:button }
    $ids = Get-Ids
    $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-For 'the Update button did not install the update' 120 { (Get-Version $root) -eq $next }
    Wait-For 'Samarchy did not open again after the Update button' 60 {
        $now = Get-Ids
        $now.Count -eq 2 -and !($now | Where-Object { $_ -in $ids }) -and (Find-Button 'Update found')
    }
    Stop-Samarchy
    'Passed: the Update button'

    Set-Content "$root\VERSION" $current -NoNewline
    Set-Content $settings '{}'
    Start-Process $exe -ArgumentList '--startup'
    Start-Sleep 1
    $ids = Get-Ids
    if ($ids.Count -ne 1) { throw "Expected only the tray app, got: $ids" }
    Wait-For 'the automatic update did not install' 120 { (Get-Version $root) -eq $next }
    Wait-For 'the tray app did not restart after the automatic update' 60 {
        $now = Get-Ids
        $now.Count -eq 1 -and $now[0] -notin $ids
    }
    Stop-Samarchy
    'Passed: the automatic update'
} catch {
    Get-Content "$box\server.log", "$env:LOCALAPPDATA\Samarchy\log.txt" -Tail 30 -ErrorAction SilentlyContinue
    throw
} finally {
    Pop-Location
    Set-Content $hosts $before -NoNewline
    ipconfig /flushdns | Out-Null
    if ($server) { Stop-Process $server }
    if ($cert) { Remove-Item "Cert:\LocalMachine\Root\$($cert.Thumbprint)" }
}
