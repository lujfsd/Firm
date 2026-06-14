param(
    [string]$HostName = "101.200.54.182",
    [string]$KeyPath = "C:\Users\Administrator\.codex\ssh\wsl_ubuntu_22_04_ed25519",
    [string]$RemoteDir = "/opt/firm-build"
)

$ErrorActionPreference = "Stop"
$Root = Resolve-Path (Join-Path $PSScriptRoot "..\..")
$Archive = Join-Path $Root "deploy\tmp\firm-src-latest.tar.gz"

Push-Location $Root
try {
    rtk tar --exclude './target' --exclude './frontend/node_modules' --exclude './deploy/tmp' -czf $Archive .
    rtk ssh -i $KeyPath "root@$HostName" "rm -rf $RemoteDir && mkdir -p $RemoteDir"
    rtk scp -i $KeyPath $Archive "root@${HostName}:/tmp/firm-src-latest.tar.gz"
    rtk ssh -i $KeyPath "root@$HostName" "tar -xzf /tmp/firm-src-latest.tar.gz -C $RemoteDir"
}
finally {
    Pop-Location
}
