# Exercise only our isolated CI kit. No provider accounts, uploads or downloads.
using namespace System.Windows.Automation
param([Parameter(Mandatory=$true)][string]$Work)
$ErrorActionPreference = "Stop"
if ($env:GITHUB_ACTIONS -ne "true") { throw "Run on an isolated Actions runner." }
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--force-renderer-accessibility"

function Wait-HubButton([Diagnostics.Process]$App, [string]$Name) {
    $deadline = [DateTime]::UtcNow.AddSeconds(40)
    $condition = [PropertyCondition]::new([AutomationElement]::ControlTypeProperty, [ControlType]::Button)
    $document = [PropertyCondition]::new([AutomationElement]::ControlTypeProperty, [ControlType]::Document)
    $names = @()
    do {
        Start-Sleep -Milliseconds 350
        $App.Refresh()
        if ($App.HasExited) { throw "The test window exited before showing $Name." }
        if ($App.MainWindowHandle -eq [IntPtr]::Zero) { continue }
        try {
            $window = [AutomationElement]::FromHandle($App.MainWindowHandle)
            # Search only page content. The native title bar also has a Close button.
            $page = $window.FindFirst([TreeScope]::Descendants, $document)
            if (!$page) { continue }
            $buttons = $page.FindAll([TreeScope]::Descendants, $condition)
            $names = @()
            foreach ($item in $buttons) {
                # Re-rendered elements can return null instead of a UIA exception.
                $label = ([string]$item.Current.Name).Trim()
                if (!$label) { continue }
                $names += $label
                if ($label.TrimEnd([char]0x2026) -eq $Name -and $item.Current.IsEnabled) {
                    return $item
                }
            }
        } catch [ElementNotAvailableException] {
            # WebView2 just replaced its initial navigation tree.
        }
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Could not find an enabled $Name button. Saw $($names -join ', ')."
}

function Invoke-HubButton([Diagnostics.Process]$App, [string]$Name) {
    $item = Wait-HubButton $App $Name
    $item.GetCurrentPattern([InvokePattern]::Pattern).Invoke()
}

function Close-HubTestWindow([Diagnostics.Process]$App) {
    if (!$App.HasExited) {
        [void]$App.CloseMainWindow()
        if (!$App.WaitForExit(5000)) { $App.Kill() }
    }
    $App.Dispose()
}

$manager = python scripts/desktop_kit.py locate $Work
if ($LASTEXITCODE -ne 0) { throw "Missing test manager." }
$installer = Start-Process -FilePath (Join-Path $Work "Installer\Install Neural Hub.exe") -PassThru
try {
    [void](Wait-HubButton $installer "Install")
    Invoke-HubButton $installer "Cancel"
    if (!$installer.WaitForExit(8000)) { throw "Cancel did not dismiss Setup." }
} finally { Close-HubTestWindow $installer }

$app = Start-Process -FilePath $manager -PassThru
try {
    Invoke-HubButton $app "Manage connections"
    # The button is enabled only after the authenticated directory has loaded.
    Invoke-HubButton $app "Add MCP server"
    [void](Wait-HubButton $app "Go online")
    Invoke-HubButton $app "Close"
    Invoke-HubButton $app "Local AI"
    Invoke-HubButton $app "Read license"
    Invoke-HubButton $app "Done"
    Invoke-HubButton $app "Apps"
    [void](Wait-HubButton $app "Set up local AI")
    Write-Output "Verified Windows setup, Apps, offline MCP prompt and the model license in WebView2."
} finally { Close-HubTestWindow $app }
