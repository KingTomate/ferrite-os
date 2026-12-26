# Regenerates core\src\roots.bin from well-known public root certificates in the Windows trust store.
# Only the names below are taken, so private or company roots on this PC never end up in the OS.
$names = 'ISRG Root X1','ISRG Root X2','DigiCert Global Root CA','DigiCert Global Root G2','DigiCert Global Root G3','DigiCert High Assurance EV Root CA','DigiCert TLS RSA4096 Root G5','DigiCert TLS ECC P384 Root G5',
 'GTS Root R1','GTS Root R2','GTS Root R3','GTS Root R4','GlobalSign','GlobalSign Root CA','GlobalSign Root R46','GlobalSign Root E46','Amazon Root CA 1','Amazon Root CA 2','Amazon Root CA 3','Amazon Root CA 4','Starfield Services Root Certificate Authority - G2',
 'USERTrust RSA Certification Authority','USERTrust ECC Certification Authority','Sectigo Public Server Authentication Root R46','Sectigo Public Server Authentication Root E46','Baltimore CyberTrust Root','Microsoft RSA Root Certificate Authority 2017','Microsoft ECC Root Certificate Authority 2017',
 'SSL.com Root Certification Authority RSA','SSL.com Root Certification Authority ECC','SSL.com TLS RSA Root CA 2022','SSL.com TLS ECC Root CA 2022','T-TeleSec GlobalRoot Class 2','D-TRUST Root Class 3 CA 2 2009','Certum Trusted Network CA','Entrust Root Certification Authority - G2'
$out = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter $out
$seen = @{}
foreach ($c in Get-ChildItem Cert:\LocalMachine\Root, Cert:\LocalMachine\AuthRoot, Cert:\CurrentUser\Root) {
    $cn = $c.GetNameInfo('SimpleName', $false)
    if ($names -notcontains $cn -or $seen[$c.Thumbprint] -or $c.NotAfter -lt (Get-Date)) { continue }
    $seen[$c.Thumbprint] = 1
    $d = $c.RawData
    # walk the DER: Certificate > TBS > [version] serial alg issuer validity subject spki
    function Len($o) { $l = [int]$d[$o+1]; if ($l -lt 128) { @(2, $l) } else { $n = $l -band 127; $v = 0; for ($i=0;$i -lt $n;$i++) { $v = $v*256 + $d[$o+2+$i] }; @((2+$n), $v) } }
    $p = (Len 0)[0]; $p += (Len $p)[0]
    if ($d[$p] -eq 0xA0) { $x = Len $p; $p += $x[0] + $x[1] }
    foreach ($skip in 1..4) { $x = Len $p; $p += $x[0] + $x[1] }
    foreach ($take in 1..2) { $x = Len $p; $n = $x[0] + $x[1]; $w.Write([uint16]$n); $w.Write($d, $p, $n); $p += $n }
    $cn
}
[IO.File]::WriteAllBytes("$PSScriptRoot\..\core\src\roots.bin", $out.ToArray())
"$($seen.Count) roots, $($out.Length) bytes"
