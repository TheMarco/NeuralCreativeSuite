# Exercise only a disposable CI kit. No provider accounts, uploads or downloads.
using namespace System.Windows.Automation
param([Parameter(Mandatory=$true)][string]$Work, [switch]$Distribution)
$ErrorActionPreference = "Stop"
if ($Distribution -and $env:SUITE_DISPOSABLE -ne '1') { throw 'Use a fresh hosted runner.' }
if ($env:GITHUB_ACTIONS -ne "true") { throw "Run on an isolated Actions runner." }
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--force-renderer-accessibility"

function Wait-HubButton([Diagnostics.Process]$App, [string]$Name) {
    $seconds = if ($Distribution -and $Name -eq 'Open Neural Hub') { 240 } else { 60 }
    $deadline = [DateTime]::UtcNow.AddSeconds($seconds)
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

function Wait-HubUpdateResult([Diagnostics.Process]$App) {
    $deadline = [DateTime]::UtcNow.AddSeconds(65)
    $message = "No local updates found. Go online in Settings to check the website."
    $status = [PropertyCondition]::new([AutomationElement]::NameProperty, $message)
    do {
        Start-Sleep -Milliseconds 350
        $App.Refresh()
        if ($App.HasExited) { throw "Hub closed during the update check." }
        try {
            $window = [AutomationElement]::FromHandle($App.MainWindowHandle)
            if ($window.FindFirst([TreeScope]::Descendants, $status) -and !$App.HasExited) { return }
        } catch [ElementNotAvailableException] {}
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "The signed local update check did not return the expected result."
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

if ($Distribution) {
    python scripts/test_desktop_release.py ready $Work
    if ($LASTEXITCODE) { throw "Expected a clean, disposable user account." }
} else {
    $manager = python scripts/desktop_kit.py locate $Work
    if ($LASTEXITCODE) { throw "Missing test manager." }
}
$installer = Start-Process -FilePath (Join-Path $Work "Installer\Install Neural Hub.exe") -PassThru
try {
    if ($Distribution) {
        Invoke-HubButton $installer "Install"
        [void](Wait-HubButton $installer "Open Neural Hub")
        Invoke-HubButton $installer "Close"
        $manager = python scripts/test_desktop_release.py manager $Work
        if ($LASTEXITCODE) { throw "Missing installed manager." }
        $link = Join-Path ([Environment]::GetFolderPath("Programs")) "Neural Hub.lnk"
        if (!(Test-Path $link) -or (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath -ne $manager) {
            throw "Missing or incorrect Start menu shortcut."
        }
    } else {
        [void](Wait-HubButton $installer "Install")
        Invoke-HubButton $installer "Cancel"
    }
    if (!$installer.WaitForExit(8000)) { throw "Could not dismiss Setup." }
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
    if ($Distribution) {
        Invoke-HubButton $app "Check for Updates"
        Wait-HubUpdateResult $app
        Write-Output "The installed Windows Hub recognized this kit as current."
    }
    Write-Output "Verified Windows setup, Apps, offline MCP prompt and the model license in WebView2."
} finally { Close-HubTestWindow $app }
