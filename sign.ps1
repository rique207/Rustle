param([Parameter(Mandatory=$true)][string]$Version)
$ErrorActionPreference='Stop'
$root=Join-Path $env:LOCALAPPDATA 'RustleSigning'
$key=Join-Path $root 'release.dpapi'
$ssl="C:\Program Files\Git\usr\bin\openssl.exe"
$asset=Join-Path $PSScriptRoot '..\Rustle-Setup-x64.exe'
$temp=Join-Path $root ([guid]::NewGuid().ToString())
New-Item $temp -ItemType Directory | Out-Null
try{
$private=Join-Path $temp 'private.pem'
$msg=Join-Path $temp 'signed.bin'
[IO.File]::WriteAllBytes($private,[Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($key),$null,[Security.Cryptography.DataProtectionScope]::CurrentUser))
$stream=[IO.File]::Create($msg)
try{$prefix=[Text.Encoding]::UTF8.GetBytes($Version+[char]10);$stream.Write($prefix,0,$prefix.Length);$bytes=[IO.File]::ReadAllBytes($asset);$stream.Write($bytes,0,$bytes.Length)}finally{$stream.Dispose()}
& $ssl pkeyutl -sign -inkey $private -rawin -in $msg -out "$asset.sig"
if($LASTEXITCODE){throw 'Falha ao assinar'}
& $ssl pkeyutl -verify -pubin -keyform DER -inkey "$PSScriptRoot\public.der" -rawin -in $msg -sigfile "$asset.sig"
if($LASTEXITCODE){throw 'Chave incompatível'}
}finally{
Remove-Item -LiteralPath $private,$msg -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $temp -ErrorAction SilentlyContinue
}
