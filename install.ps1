# Installs the latest Reelhand release for Windows.
#   irm https://raw.githubusercontent.com/digitaldanis/reelhand/main/install.ps1 | iex
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $name = 'reelhand-x86_64-pc-windows-msvc'
    $url = 'https://github.com/digitaldanis/reelhand/releases/latest/download'
    $bin = Join-Path $env:LOCALAPPDATA 'Programs\reelhand'
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid())
    New-Item -ItemType Directory $tmp | Out-Null
    try {
        Write-Host "Downloading $name ..."
        Invoke-WebRequest "$url/$name.zip" -OutFile "$tmp\$name.zip" -UseBasicParsing
        Invoke-WebRequest "$url/$name.zip.sha256" -OutFile "$tmp\sum" -UseBasicParsing
        $expected = ((Get-Content "$tmp\sum" -Raw).Trim() -split '\s+')[0]
        $actual = (Get-FileHash "$tmp\$name.zip" -Algorithm SHA256).Hash
        if ($actual -ne $expected) { throw 'the download is damaged' }
        Expand-Archive "$tmp\$name.zip" $tmp
        New-Item -ItemType Directory $bin -Force | Out-Null
        Copy-Item "$tmp\$name\reelhand.exe" $bin -Force
    } finally {
        Remove-Item $tmp -Recurse -Force
    }
    $path = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (($path -split ';') -notcontains $bin) {
        [Environment]::SetEnvironmentVariable('Path', "$path;$bin".TrimStart(';'), 'User')
    }
    if (($env:Path -split ';') -notcontains $bin) { $env:Path += ";$bin" }
    Write-Host "Installed $(& "$bin\reelhand.exe" --version) in $bin"
    foreach ($tool in 'ffmpeg', 'yt-dlp') {
        if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { Write-Host "Still needed: $tool" }
    }
    Write-Host 'Next: reelhand init'
}
