param([Parameter(Mandatory)][string]$Logs)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$schema = Join-Path $PSScriptRoot '../schemas/neural-material-compare.v1.json'
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
$program = (Get-Command (Join-Path $target 'debug/examples/neural_material')).Source
$errors = @('ok', 'run_failed', 'invalid_arguments', 'missing_input', 'unsupported_hardware')

function Test-NeuralResult([string]$Name, [string[]]$Options, [int[]]$Expected) {
    $stderr = Join-Path $Logs "$Name-errors.log"
    $output = & $program @Options 2> $stderr
    $exit = $LASTEXITCODE
    if ($exit -notin $Expected -or @($output).Count -ne 1) {
        throw "$Name exited with $exit or emitted multiple lines. See $stderr"
    }
    Set-Content -LiteralPath (Join-Path $Logs "$Name.json") -Value $output -Encoding utf8
    if ($PSVersionTable.PSVersion -ge [version]'7.4' -and !(Test-Json -Json $output -SchemaFile $schema)) {
        throw "$Name produced invalid comparison JSON"
    }
    $report = $output | ConvertFrom-Json
    if ($report.schema_version -ne 1 -or !$report.run_id) { throw "$Name is missing run metadata" }
    if ($exit -ne 0) {
        if ($report.status -ne 'error' -or $report.error.code -ne $errors[$exit] -or
            $report.result -or !(Get-Item -LiteralPath $stderr).Length) { throw "$Name reported the wrong error" }
        if ($Expected.Count -gt 1) {
            Write-Host "SKIP $Name ($($report.error.message))"
            return
        }
    } else {
        if ($report.status -ne 'ok' -or $report.result.candidate -ne $Options[-1] -or
            $report.result.cases.Count -ne 3) { throw "$Name returned the wrong comparison" }
        foreach ($pair in $report.result.cases) {
            $delta = $pair.candidate.gpu_ms - $pair.baseline.gpu_ms
            if ([math]::Abs($delta - $pair.gpu_delta_ms) -gt 1e-12) { throw "$Name reported a wrong delta" }
        }
    }
    Write-Host "PASS $Name"
}

$compare = @('compare', 'cooperative-vector')
Test-NeuralResult 'neural-invalid' @('compare', '--unknown') 2
Test-NeuralResult 'neural-unsupported' (@('--graphics-mode', 'capture') + $compare) 4
Push-Location $Logs
try {
    Test-NeuralResult 'neural-missing' $compare 3
} finally { Pop-Location }
$debugSetting = $env:ZENITH_SHADER_DEBUG
try {
    $env:ZENITH_SHADER_DEBUG = 'invalid'
    Test-NeuralResult 'neural-failed' $compare 1
} finally { $env:ZENITH_SHADER_DEBUG = $debugSetting }
foreach ($id in 'cooperative-vector', 'cooperative-matrix', 'cooperative-matrix2') {
    Test-NeuralResult "neural-$id" @('compare', $id) @(0, 4)
}
