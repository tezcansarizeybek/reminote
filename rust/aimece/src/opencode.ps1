# OpenCode'un Windows için kurulum betiği yok. Resmî betiğin indirdiği paketi aynı klasöre kurar.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$folder = Join-Path $env:USERPROFILE '.opencode\bin'
$target = Join-Path $folder 'opencode.exe'
$latest = [string](Invoke-RestMethod -UseBasicParsing 'https://opencode.ai/update/api/latest/cli/npm').version
if ($latest -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') { throw 'OpenCode sürüm bilgisi alınamadı' }
function Read-Version($exe) { ([string](& $exe --version)).Trim().Split(' ')[-1].TrimStart('v') }
$current = $env:AIMECE_OPENCODE
if ($current -and (Test-Path $current) -and (Read-Version $current) -eq $latest) { exit 0 }

$kind = 'x64'
if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { $kind = 'arm64' }
else {
    # AVX2 olmayan işlemciler ayrı paket ister.
    $cpu = Add-Type -PassThru -Name Cpu -Namespace AImece -MemberDefinition '[DllImport("kernel32.dll")] public static extern bool IsProcessorFeaturePresent(int feature);'
    if (-not $cpu::IsProcessorFeaturePresent(40)) { $kind = 'x64-baseline' }
}
$dist = (Invoke-RestMethod -UseBasicParsing ('https://registry.npmjs.org/@opencode%2fcli-windows-' + $kind + '/' + $latest)).dist
if (-not ([string]$dist.tarball).StartsWith('https://registry.npmjs.org/')) { throw 'OpenCode paket adresi beklenmiyor' }
$work = Join-Path ([IO.Path]::GetTempPath()) ('aimece-opencode-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $work | Out-Null
try {
    $package = Join-Path $work 'paket.tgz'
    Invoke-WebRequest -UseBasicParsing -Uri $dist.tarball -OutFile $package
    $stream = [IO.File]::OpenRead($package)
    try { $hash = 'sha512-' + [Convert]::ToBase64String([Security.Cryptography.SHA512]::Create().ComputeHash($stream)) }
    finally { $stream.Dispose() }
    if ($hash -cne $dist.integrity) { throw 'OpenCode paketinin sağlaması tutmadı' }
    & (Join-Path $env:SystemRoot 'System32\tar.exe') -xzf $package -C $work 'package/bin/opencode.exe'
    $fresh = Join-Path $work 'package\bin\opencode.exe'
    if ($LASTEXITCODE -or -not (Test-Path $fresh)) { throw 'OpenCode paketi açılamadı' }
    if ((Read-Version $fresh) -ne $latest) { throw 'İndirilen OpenCode çalışmadı' }
    # Uygulama, elindeki istemcilerden en son yazılanı seçer.
    (Get-Item $fresh).LastWriteTime = Get-Date
    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    Get-ChildItem $folder -Filter 'opencode.exe.eski-*' | Remove-Item -Force -ErrorAction SilentlyContinue
    # Çalışan dosya silinemez ama adı değiştirilebilir.
    $old = $target + '.eski-' + [guid]::NewGuid()
    if (Test-Path $target) { Move-Item $target $old }
    try { Move-Item $fresh $target }
    catch {
        if (Test-Path $old) { Move-Item $old $target }
        throw
    }
    Remove-Item $old -Force -ErrorAction SilentlyContinue
}
finally { Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue }
exit 0
