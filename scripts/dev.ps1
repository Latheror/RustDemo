param(
    [ValidateSet("server", "web", "full")]
    [string]$Mode = "server"
)

$ErrorActionPreference = "Stop"
$workspaceRoot = Split-Path -Parent $PSScriptRoot
$previousLocation = Get-Location
Set-Location $workspaceRoot

if (-not $env:ADMIN_TOKEN) {
    $env:ADMIN_TOKEN = "local-rustchat-development-token"
}
if (-not $env:DATABASE_URL) {
    $env:DATABASE_URL = "sqlite://rustchat-dev.db"
}
if (-not $env:RUST_LOG) {
    $env:RUST_LOG = "rustchat_server=info"
}

try {
    if ($Mode -eq "web") {
        npm --prefix web run dev -- --open
        exit $LASTEXITCODE
    }

    npm --prefix web run build
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }

    if ($Mode -eq "server") {
        cargo run -p rustchat-server -- --bind 127.0.0.1:3000
        exit $LASTEXITCODE
    }

    cargo build -p rustchat-server
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }

    $serverExecutable = Join-Path $workspaceRoot "target\debug\rustchat-server.exe"
    $serverProcess = Start-Process -FilePath $serverExecutable -ArgumentList @(
        "--bind",
        "127.0.0.1:3000"
    ) -WorkingDirectory $workspaceRoot -PassThru
    try {
        npm --prefix web run dev -- --open
        exit $LASTEXITCODE
    }
    finally {
        $runningProcess = Get-Process -Id $serverProcess.Id -ErrorAction SilentlyContinue
        if ($runningProcess) {
            Stop-Process -Id $serverProcess.Id
        }
    }
}
finally {
    Set-Location $previousLocation
}
