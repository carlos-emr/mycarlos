param(
  [Parameter(Mandatory)][ValidateSet('State', 'OpenWith', 'SendTo')][string]$Action,
  [Parameter(Mandatory)][string]$InstallDir,
  [Parameter(ValueFromRemainingArguments)][string[]]$Files = @()
)
# The Windows shell's side of "Open with" and "Send to" (#23), for
# tests/native-windows/open-with-send-to.spec.ts. Prints one JSON object.
#
#   State     what the installer left in the registry and the Send To folder for $InstallDir:
#             the ProgID's open command, whether .pdf\OpenWithProgids names it, the .pdf defaults
#             (HKCU, the merged HKEY_CLASSES_ROOT, Explorer's UserChoice), the Send To shortcuts
#             pointing into $InstallDir, and every HKCU\Software\Classes entry that mentions the
#             install folder or the ProgID.
#   OpenWith  what choosing "Open with > myCarlos" runs: ShellExecuteEx of the file with the
#             ProgID as its class, so Windows reads and runs the registered open command.
#   SendTo    what choosing "Send to > myCarlos" runs: the Send To shortcut started with the
#             files as its arguments.
#
# HKCU only: the installer is per-user. FAKE files only.
$ErrorActionPreference = 'Stop'
$ProgId = 'ca.carlos.mycarlos.pdf'
$Classes = 'HKCU:\Software\Classes'

function Get-DefaultValue([string]$Path) {
  $key = Get-Item -LiteralPath $Path -ErrorAction SilentlyContinue
  if ($null -eq $key) { return $null }
  return $key.GetValue('')
}

function Get-SendToLinks([string]$Folder) {
  $shell = New-Object -ComObject WScript.Shell
  $sendTo = [Environment]::GetFolderPath('SendTo')
  @(Get-ChildItem -LiteralPath $sendTo -Filter '*.lnk' -ErrorAction SilentlyContinue | ForEach-Object {
      $target = $shell.CreateShortcut($_.FullName).TargetPath
      if ($target -and $target.StartsWith($Folder.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase)) {
        [pscustomobject]@{ link = $_.FullName; name = $_.BaseName; target = $target }
      }
    })
}

# Registry keys under HKCU\Software\Classes whose name, value names or data contain $Text. Not
# "Local Settings": Windows itself records there every program the shell has started (MuiCache),
# which is Windows's cache, not an entry of the installer.
function Find-ClassesEntries([string]$Text) {
  $lines = & reg.exe query 'HKCU\Software\Classes' /s /f $Text 2>$null
  @($lines | Where-Object {
      $_ -like 'HKEY_CURRENT_USER\*' -and $_ -notlike 'HKEY_CURRENT_USER\Software\Classes\Local Settings\*'
    } | ForEach-Object { $_.Trim() })
}

switch ($Action) {
  'State' {
    $openWith = Get-Item -LiteralPath "$Classes\.pdf\OpenWithProgids" -ErrorAction SilentlyContinue
    $friendly = Get-ItemProperty -LiteralPath "$Classes\$ProgId\shell\open" -Name FriendlyAppName -ErrorAction SilentlyContinue
    $choice = Get-ItemProperty -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf\UserChoice' -Name ProgId -ErrorAction SilentlyContinue
    $folder = (Resolve-Path -LiteralPath $InstallDir -ErrorAction SilentlyContinue)
    $folder = if ($folder) { $folder.ProviderPath } else { $InstallDir }
    [pscustomobject]@{
      progIdCommand  = Get-DefaultValue "$Classes\$ProgId\shell\open\command"
      friendlyName   = if ($friendly) { $friendly.FriendlyAppName } else { $null }
      offered        = [bool]($openWith -and ($openWith.GetValueNames() -contains $ProgId))
      hkcuPdfDefault = Get-DefaultValue "$Classes\.pdf"
      hkcrPdfDefault = Get-DefaultValue 'Registry::HKEY_CLASSES_ROOT\.pdf'
      userChoice     = if ($choice) { $choice.ProgId } else { $null }
      sendTo         = @(Get-SendToLinks $folder)
      mentions       = @(Find-ClassesEntries $folder) + @(Find-ClassesEntries $ProgId)
      exe            = Join-Path $folder 'mycarlos-tauri-poc.exe'
    } | ConvertTo-Json -Compress -Depth 4
  }
  'OpenWith' {
    if ($Files.Count -ne 1) { throw 'OpenWith takes one file' }
    Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class MyCarlosOpenWith {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct Info {
    public int cbSize; public uint fMask; public IntPtr hwnd;
    public string lpVerb; public string lpFile; public string lpParameters; public string lpDirectory;
    public int nShow; public IntPtr hInstApp; public IntPtr lpIDList; public string lpClass;
    public IntPtr hkeyClass; public uint dwHotKey; public IntPtr hIconOrMonitor; public IntPtr hProcess;
  }
  [DllImport("shell32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
  static extern bool ShellExecuteExW(ref Info info);
  [DllImport("kernel32.dll")] static extern int GetProcessId(IntPtr process);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
  // SEE_MASK_CLASSNAME | SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI
  public static int[] Open(string file, string progId) {
    var info = new Info();
    info.cbSize = Marshal.SizeOf(typeof(Info));
    info.fMask = 0x1 | 0x40 | 0x100 | 0x400;
    info.lpVerb = "open"; info.lpFile = file; info.lpClass = progId; info.nShow = 1;
    if (!ShellExecuteExW(ref info)) return new[] { Marshal.GetLastWin32Error(), 0 };
    int pid = info.hProcess == IntPtr.Zero ? 0 : GetProcessId(info.hProcess);
    if (info.hProcess != IntPtr.Zero) CloseHandle(info.hProcess);
    return new[] { 0, pid };
  }
}
'@
    $result = [MyCarlosOpenWith]::Open($Files[0], $ProgId)
    [pscustomobject]@{ error = $result[0]; pid = $result[1] } | ConvertTo-Json -Compress
  }
  'SendTo' {
    $links = @(Get-SendToLinks $InstallDir)
    if ($links.Count -ne 1) { throw "Expected one Send To shortcut into the install folder, found $($links.Count)" }
    # Each path one quoted argument, as Explorer passes the selected files.
    $arguments = @($Files | ForEach-Object { '"' + $_ + '"' })
    $started = Start-Process -FilePath $links[0].link -ArgumentList $arguments -PassThru
    [pscustomobject]@{ link = $links[0].name; pid = $started.Id } | ConvertTo-Json -Compress
  }
}
