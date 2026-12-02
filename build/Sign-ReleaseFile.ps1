[CmdletBinding(DefaultParameterSetName = 'File')]
param(
    [Parameter(Mandatory, ParameterSetName = 'File')]
    [string]$Path,
    [Parameter(ParameterSetName = 'File')]
    [switch]$VerifyOnly,
    [Parameter(Mandatory, ParameterSetName = 'Configuration')]
    [switch]$CheckConfiguration
)

$ErrorActionPreference = 'Stop'
$publisher = 'CoreWatch'
$partnerCenterPublisher = '2295FD1F-8FD6-46D0-88DD-4673418EBBBD'
$signTool = $env:RUSTCOREWATCH_SIGNTOOL
if (-not $signTool) {
    $signTool = (Get-Command signtool.exe -ErrorAction Stop).Source
}
if (-not (Test-Path -LiteralPath $signTool -PathType Leaf)) {
    throw 'Set RUSTCOREWATCH_SIGNTOOL to the Windows SDK SignTool executable.'
}

if (-not $VerifyOnly) {
    $timestamp = 'http://timestamp.acs.microsoft.com'
    $signArgs = @('sign', '/fd', 'SHA256', '/tr', $timestamp, '/td', 'SHA256')
    $dlib = $env:RUSTCOREWATCH_SIGNING_DLIB
    $metadata = $env:RUSTCOREWATCH_SIGNING_METADATA
    if ($dlib -or $metadata) {
        if (-not $dlib -or -not $metadata -or
            -not (Test-Path -LiteralPath $dlib -PathType Leaf) -or
            -not (Test-Path -LiteralPath $metadata -PathType Leaf)) {
            throw 'Set both RUSTCOREWATCH_SIGNING_DLIB and RUSTCOREWATCH_SIGNING_METADATA to valid Artifact Signing files.'
        }
        $signArgs += '/dlib', $dlib, '/dmdf', $metadata
    } else {
        $thumbprint = $env:RUSTCOREWATCH_SIGNING_THUMBPRINT -replace '\s', ''
        if ($thumbprint -notmatch '^[a-fA-F0-9]{40}$') {
            throw 'Configure Azure Artifact Signing or set RUSTCOREWATCH_SIGNING_THUMBPRINT for a public signing certificate.'
        }
        $signArgs += '/sha1', $thumbprint
    }
    if ($CheckConfiguration) { return }

    & $signTool @signArgs $Path
    if ($LASTEXITCODE -ne 0) { throw "SignTool could not sign $Path (exit $LASTEXITCODE)." }
}

& $signTool verify /pa /all /tw $Path
if ($LASTEXITCODE -ne 0) { throw "Signature verification failed for $Path (exit $LASTEXITCODE)." }
$signature = Get-AuthenticodeSignature -LiteralPath $Path
$name = if ($signature.SignerCertificate) {
    $signature.SignerCertificate.GetNameInfo([Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false)
}
$validPublisher = ($name -ceq $publisher) -or ($name -ieq $partnerCenterPublisher)
if ($signature.Status -ne 'Valid' -or -not $validPublisher -or -not $signature.TimeStamperCertificate) {
    throw "Expected a trusted, timestamped signature from $publisher (or CN=$partnerCenterPublisher) on $Path."
}
