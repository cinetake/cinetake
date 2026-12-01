# Private filesystem ownership for the generated-window acceptance runner.
Set-StrictMode -Version Latest

function Assert-WindowCondition([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

function Get-CheckedWindowPath([string]$Path, [bool]$Directory) {
    Assert-WindowCondition ([IO.Path]::IsPathRooted($Path)) 'Supply absolute filesystem paths'
    $full = [IO.Path]::GetFullPath($Path)
    $attributes = [IO.File]::GetAttributes($full)
    $isDirectory = ($attributes -band [IO.FileAttributes]::Directory) -ne 0
    Assert-WindowCondition ($isDirectory -eq $Directory) "Unexpected path kind: $full"
    Assert-WindowAncestors $full
    $full
}

function Assert-WindowAncestors([string]$Path) {
    $current = [IO.Path]::GetFullPath($Path)
    while ($null -ne $current) {
        $attributes = [IO.File]::GetAttributes($current)
        Assert-WindowCondition (($attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0) "Reparse paths are not permitted: $current"
        $parent = [IO.Directory]::GetParent($current)
        $current = if ($null -eq $parent) { $null } else { $parent.FullName }
    }
}

function New-ExclusiveWindowDirectory([string]$Path) {
    if ($null -eq ('CtTools.OwnedWindowAcceptance.DirectoryCreator' -as [type])) {
        # Directory.CreateDirectory adopts existing directories. The native call
        # instead atomically fails if this exact fresh GUID name already exists.
        Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
namespace CtTools.OwnedWindowAcceptance {
    public static class DirectoryCreator {
        [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool CreateDirectoryW(string path, IntPtr attributes);
        public static void Create(string path) {
            if (!CreateDirectoryW(path, IntPtr.Zero))
                throw new Win32Exception(Marshal.GetLastWin32Error(), "Create exclusive acceptance directory");
        }
    }
}
'@
    }
    Assert-WindowAncestors ([IO.Path]::GetDirectoryName($Path))
    [CtTools.OwnedWindowAcceptance.DirectoryCreator]::Create($Path)
}

function Write-WindowOwner([string]$Path, [string]$Token) {
    $bytes = [Text.Encoding]::ASCII.GetBytes($Token)
    $stream = [IO.File]::Open($Path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try {
        try { $stream.Write($bytes, 0, $bytes.Length); $stream.Flush($true) }
        finally { $stream.Dispose() }
    } catch {
        # CreateNew succeeded, so a partial marker is still our own file.
        Remove-Item -LiteralPath $Path -ErrorAction Stop
        throw
    }
}

function Remove-WindowStage([string]$Directory, [string]$Parent, [string]$Token) {
    $full = [IO.Path]::GetFullPath($Directory).TrimEnd('\')
    $expectedParent = [IO.Path]::GetFullPath($Parent).TrimEnd('\')
    $actualParent = [IO.Path]::GetDirectoryName($full).TrimEnd('\')
    Assert-WindowCondition ($actualParent.Equals($expectedParent, [StringComparison]::OrdinalIgnoreCase)) 'Cleanup target is outside its exact owned parent'
    Assert-WindowCondition ([IO.Path]::GetFileName($full) -ceq ('ct-owned-window-stage-' + $Token)) 'Cleanup target is not this invocation'
    Assert-WindowAncestors $full
    $owner = Join-Path $full '.owner'
    Assert-WindowAncestors $owner
    Assert-WindowCondition ((Get-Item -LiteralPath $owner).Length -eq $Token.Length) 'Cleanup ownership marker changed'
    Assert-WindowCondition ([IO.File]::ReadAllText($owner) -ceq $Token) 'Cleanup ownership token changed'
    $pending = New-Object 'Collections.Generic.Stack[string]'
    $pending.Push($full)
    $visited = 0
    while ($pending.Count -gt 0) {
        $item = $pending.Pop()
        $visited++
        Assert-WindowCondition ($visited -le 4096) 'Unexpectedly large acceptance tree; refusing recursive cleanup'
        $attributes = [IO.File]::GetAttributes($item)
        Assert-WindowCondition (($attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0) "Cleanup refuses a reparse entry: $item"
        if (($attributes -band [IO.FileAttributes]::Directory) -ne 0) {
            foreach ($child in [IO.Directory]::EnumerateFileSystemEntries($item)) { $pending.Push($child) }
        }
    }
    # The owned process tree is stopped before this walk; never enumerate in one
    # shell and delegate deletion to another shell or a constructed command line.
    Remove-Item -LiteralPath $full -Recurse -Force -ErrorAction Stop
    Assert-WindowCondition (-not (Test-Path -LiteralPath $full)) 'Owned acceptance files remain after cleanup'
}
