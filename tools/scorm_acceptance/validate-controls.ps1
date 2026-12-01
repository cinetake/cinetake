# Validate the offline control closure of a generated single-SCO package.
# Supply hashes of an independently approved control set. This tool never
# acquires or changes schemas and does not check redistribution or LMS behavior.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$ArchivePath,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$CpSha256,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$AdlSha256,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$XmlSha256
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
Add-Type -AssemblyName System.IO.Compression

$limit = 1MB
$cp = 'imscp_rootv1p1p2.xsd'
$adl = 'adlcp_rootv1p2.xsd'
$xml = 'ims_xml.xsd'
$namespaces = @{
    $cp = 'http://www.imsproject.org/xsd/imscp_rootv1p1p2'
    $adl = 'http://www.adlnet.org/xsd/adlcp_rootv1p2'
    $xml = 'http://www.w3.org/XML/1998/namespace'
}
$digests = @{ $cp = $CpSha256; $adl = $AdlSha256; $xml = $XmlSha256 }

function Assert-ClassicDirectory([IO.FileStream]$Stream) {
    # The application's bounded profile writes a comment-free, single-disk ZIP32.
    if ($Stream.Length -lt 22 -or $Stream.Length -ge [uint32]::MaxValue) {
        throw 'Expected a bounded ZIP32 package.'
    }
    $null = $Stream.Seek(-22, [IO.SeekOrigin]::End)
    $reader = [IO.BinaryReader]::new($Stream, [Text.Encoding]::UTF8, $true)
    try {
        $signature = $reader.ReadUInt32()
        $disk = $reader.ReadUInt16()
        $directoryDisk = $reader.ReadUInt16()
        $localCount = $reader.ReadUInt16()
        $count = $reader.ReadUInt16()
        $size = $reader.ReadUInt32()
        $offset = $reader.ReadUInt32()
        $comment = $reader.ReadUInt16()
        if ($signature -ne 0x06054b50 -or $disk -ne 0 -or $directoryDisk -ne 0 -or $comment -ne 0 -or
            $localCount -ne $count -or $count -eq 0 -or $count -gt 256 -or $size -gt 2MB -or
            ([long]$offset + $size) -ne ($Stream.Length - 22)) {
            throw 'Expected the classic single-disk ZIP32 directory at the end of the package.'
        }
    } finally {
        $reader.Dispose()
        $Stream.Position = 0
    }
}

function Read-ControlBytes([IO.Compression.ZipArchive]$Archive, [string]$Name) {
    $matches = @($Archive.Entries | Where-Object { $_.FullName -ieq $Name })
    if ($matches.Count -ne 1 -or $matches[0].FullName -cne $Name) {
        throw "Expected one root package member named $Name."
    }
    $entry = $matches[0]
    if ($entry.Length -lt 1 -or $entry.Length -gt $limit) { throw "Control file exceeds its bound: $Name" }
    $data = [byte[]]::new([int]$entry.Length)
    $content = $entry.Open()
    try {
        $read = 0
        while ($read -lt $data.Length) {
            $chunk = $content.Read($data, $read, $data.Length - $read)
            if ($chunk -eq 0) { throw "Truncated control file: $Name" }
            $read += $chunk
        }
        if ($content.ReadByte() -ne -1) { throw "Unexpected trailing control bytes: $Name" }
        return ,$data
    } finally {
        $content.Dispose()
    }
}

function New-OfflineReader([IO.Stream]$Stream) {
    $settings = [Xml.XmlReaderSettings]::new()
    $settings.DtdProcessing = [Xml.DtdProcessing]::Prohibit
    $settings.XmlResolver = $null
    $settings.MaxCharactersInDocument = $limit
    $settings.CloseInput = $true
    [Xml.XmlReader]::Create($Stream, $settings)
}

$onInvalid = [Xml.Schema.ValidationEventHandler]{ param($Source, $Event) throw $Event.Exception }
$schemas = @{}
$path = (Resolve-Path -LiteralPath $ArchivePath -ErrorAction Stop).ProviderPath
$file = [IO.File]::Open($path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
$zip = $null
$hash = [Security.Cryptography.SHA256]::Create()
try {
    Assert-ClassicDirectory $file
    $zip = [IO.Compression.ZipArchive]::new($file, [IO.Compression.ZipArchiveMode]::Read, $true)
    foreach ($name in @($xml, $cp, $adl)) {
        $bytes = Read-ControlBytes $zip $name
        $actual = [BitConverter]::ToString($hash.ComputeHash($bytes)).Replace('-', '')
        if ($actual -ine $digests[$name]) { throw "Unapproved control-file bytes: $name" }
        $reader = New-OfflineReader ([IO.MemoryStream]::new($bytes, $false))
        try { $schema = [Xml.Schema.XmlSchema]::Read($reader, $onInvalid) }
        finally { $reader.Dispose() }
        if ($schema.TargetNamespace -cne $namespaces[$name]) { throw "Unexpected control namespace: $name" }
        $schemas[$name] = $schema
    }

    $schemaSet = [Xml.Schema.XmlSchemaSet]::new()
    $schemaSet.XmlResolver = $null
    $schemaSet.add_ValidationEventHandler($onInvalid)
    $dependency = @{ $cp = $xml; $adl = $cp }
    foreach ($name in @($xml, $cp, $adl)) {
        $expectedImports = if ($dependency.ContainsKey($name)) { 1 } else { 0 }
        if ($schemas[$name].Includes.Count -ne $expectedImports) {
            throw "Unexpected control dependency count: $name"
        }
        foreach ($edge in $schemas[$name].Includes) {
            $target = $dependency[$name]
            if ($edge -isnot [Xml.Schema.XmlSchemaImport] -or $edge.Namespace -cne $namespaces[$target] -or
                $edge.SchemaLocation -cne $target) {
                throw "Unexpected control dependency: $name"
            }
            # Link to the already checked in-memory schema. No URI resolver runs.
            $edge.Schema = $schemas[$target]
        }
        $null = $schemaSet.Add($schemas[$name])
    }
    $schemaSet.Compile()

    $manifest = [Xml.XmlDocument]::new()
    $manifest.XmlResolver = $null
    $reader = New-OfflineReader ([IO.MemoryStream]::new((Read-ControlBytes $zip 'imsmanifest.xml'), $false))
    try { $manifest.Load($reader) }
    finally { $reader.Dispose() }
    if ($manifest.DocumentElement.LocalName -cne 'manifest' -or
        $manifest.DocumentElement.NamespaceURI -cne $namespaces[$cp]) {
        throw 'Unexpected SCORM manifest root.'
    }
    $locations = $manifest.DocumentElement.GetAttribute('schemaLocation', 'http://www.w3.org/2001/XMLSchema-instance').Trim() -split '\s+'
    if ($locations.Count -ne 4) { throw 'Declare the two root SCORM manifest schemas with local member names.' }
    $declared = @{}
    for ($index = 0; $index -lt $locations.Count; $index += 2) {
        $namespace = $locations[$index]
        if ($declared.ContainsKey($namespace)) { throw 'Duplicate manifest schema declaration.' }
        $declared[$namespace] = $locations[$index + 1]
    }
    if ($declared[$namespaces[$cp]] -cne $cp -or $declared[$namespaces[$adl]] -cne $adl) {
        throw 'Manifest schema declarations must refer to the approved root control files.'
    }
    $manifest.Schemas = $schemaSet
    try { $manifest.Validate($onInvalid) }
    catch { throw "Manifest schema validation failed. $($_.Exception.Message)" }
    Write-Output 'PASS: manifest validates with the supplied offline SCORM control closure.'
} finally {
    $hash.Dispose()
    if ($null -ne $zip) { $zip.Dispose() }
    $file.Dispose()
}
