# Adds the application icon to a built executable: run this after `blood build`.
#
# Blood has no resource step and lld-link accepts only one resource object, which the
# toolchain already fills with its own manifest and version `.res`. These Win32 update
# APIs append RT_ICON and RT_GROUP_ICON to the existing resource section instead, so the
# icon shows in Explorer and, once the window asks for it, in the taskbar.
param(
  [string]$Exe = "$PSScriptRoot\..\savesbinder.exe",
  [string]$Ico = "$PSScriptRoot\floppy-icon.ico"
)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path

# Add-Type defines the type in the current session, so a second run in the same
# PowerShell window would otherwise fail on the name already existing.
if (-not ('SavesbIconRes' -as [type])) {
  Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class SavesbIconRes {
  [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
  public static extern IntPtr BeginUpdateResourceW(string fileName, [MarshalAs(UnmanagedType.Bool)] bool deleteExisting);

  [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
  public static extern bool UpdateResource(IntPtr handle, IntPtr type, IntPtr name, ushort language, byte[] data, uint size);

  [DllImport("kernel32.dll", SetLastError = true)]
  [return: MarshalAs(UnmanagedType.Bool)]
  public static extern bool EndUpdateResource(IntPtr handle, bool discard);
}
'@
}

$bytes = [System.IO.File]::ReadAllBytes($Ico)
if ($bytes.Length -lt 6) { throw "not an .ico: $Ico" }
$count = [BitConverter]::ToUInt16($bytes, 4)
if ($count -eq 0) { throw "empty .ico: $Ico" }

$RT_ICON = [IntPtr]3
$RT_GROUP_ICON = [IntPtr]14

# RT_GROUP_ICON data: a 6-byte header then one 14-byte entry per image naming its RT_ICON id.
$group = New-Object System.Collections.Generic.List[byte]
foreach ($v in @(0, 1)) { $group.Add([byte]($v -band 0xFF)); $group.Add([byte](($v -shr 8) -band 0xFF)) }
$group.Add([byte]($count -band 0xFF)); $group.Add([byte](($count -shr 8) -band 0xFF))
for ($i = 0; $i -lt $count; $i++) {
  $e = 6 + $i * 16
  # An .ico entry is 16 bytes; the group entry keeps its first 12 and ends with the RT_ICON id.
  for ($k = 0; $k -lt 12; $k++) { $group.Add($bytes[$e + $k]) }
  $group.Add([byte](($i + 1) -band 0xFF)); $group.Add([byte]((($i + 1) -shr 8) -band 0xFF))
}

$handle = [SavesbIconRes]::BeginUpdateResourceW($Exe, $false)
if ($handle -eq [IntPtr]::Zero) { throw "BeginUpdateResource failed: $([System.Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
try {
  for ($i = 0; $i -lt $count; $i++) {
    $size = [BitConverter]::ToUInt32($bytes, 6 + $i * 16 + 8)
    $offset = [BitConverter]::ToUInt32($bytes, 6 + $i * 16 + 12)
    $data = New-Object byte[] $size
    [Array]::Copy($bytes, $offset, $data, 0, $size)
    if (-not [SavesbIconRes]::UpdateResource($handle, $RT_ICON, [IntPtr]($i + 1), 0, $data, [uint32]$size)) {
      throw "UpdateResource RT_ICON $($i + 1) failed: $([System.Runtime.InteropServices.Marshal]::GetLastWin32Error())"
    }
  }
  if (-not [SavesbIconRes]::UpdateResource($handle, $RT_GROUP_ICON, [IntPtr]1, 0, $group.ToArray(), [uint32]$group.Count)) {
    throw "UpdateResource RT_GROUP_ICON failed: $([System.Runtime.InteropServices.Marshal]::GetLastWin32Error())"
  }
} finally {
  if (-not [SavesbIconRes]::EndUpdateResource($handle, $false)) {
    throw "EndUpdateResource failed: $([System.Runtime.InteropServices.Marshal]::GetLastWin32Error())"
  }
}
"wrote icon into $Exe ($count image(s))"

