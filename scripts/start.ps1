# From nothing to Claude Code with Wisply on a Windows PC, with every step shown. In PowerShell:
#   irm https://raw.githubusercontent.com/QDHShamiro/Wisply/main/scripts/start.ps1 | iex
# It installs Git (winget) and Claude Code (its official installer) if they are missing, then starts Claude Code in this
# window with the task to set up Wisply. WISPLY_NO_START=1 stops before that. Plain ASCII, so every console shows it.
& {
    $ErrorActionPreference = 'Continue'
    $german = (Get-UICulture).TwoLetterISOLanguageName -eq 'de'
    $began = Get-Date
    function Text($en, $de) { if ($german) { $de } else { $en } }
    function Step($n, $what) {
        $bar = ('#' * (5 * ($n - 1))).PadRight(20, '.')
        Write-Host ''
        Write-Host "[$bar] $n/4  $what" -ForegroundColor Cyan
    }
    function Good($what) { Write-Host "  ok   $what" -ForegroundColor Green }
    function Bad($what) { Write-Host "  !!   $what" -ForegroundColor Yellow }
    function Find($name) { (Get-Command $name -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source }
    function Update-Path {
        $all = [Environment]::GetEnvironmentVariable('Path', 'Machine'), [Environment]::GetEnvironmentVariable('Path', 'User')
        $env:Path = (@($env:Path) + $all + "$env:USERPROFILE\.local\bin" | Where-Object { $_ }) -join ';'
    }
    # The installer of Claude Code leaves its folder out of PATH, so `claude` would be unknown in the next window.
    function Save-Path($dir) {
        $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')
        $old = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
        $has = $old -split ';' | Where-Object { [Environment]::ExpandEnvironmentVariables($_).TrimEnd('\') -eq $dir }
        if (-not $has) {
            $key.SetValue('Path', (@($old.TrimEnd(';'), $dir) | Where-Object { $_ }) -join ';', 'ExpandString')
            # Setting any variable this way tells Windows that the environment changed.
            [Environment]::SetEnvironmentVariable('WISPLY_START', '1', 'User')
            [Environment]::SetEnvironmentVariable('WISPLY_START', $null, 'User')
        }
        $key.Close()
    }
    Update-Path

    Step 1 (Text 'Git' 'Git')
    if (Find 'git') {
        Good (Text 'already here' 'schon da')
    } elseif (Find 'winget') {
        Write-Host (Text '  Windows may ask once: click Yes.' '  Windows fragt vielleicht einmal nach: Ja klicken.')
        winget install -e --id Git.Git --source winget --accept-source-agreements --accept-package-agreements | Out-Host
        Update-Path
        if (Find 'git') { Good (Text 'installed' 'installiert') } else { Bad (Text 'not installed, Claude takes care of it' 'nicht installiert, Claude kuemmert sich darum') }
    } else {
        Bad (Text 'no winget on this PC, Claude takes care of Git' 'kein winget auf diesem PC, Claude kuemmert sich um Git')
    }

    Step 2 'Claude Code'
    if (Find 'claude') {
        Good (Text 'already here' 'schon da')
    } else {
        $log = [IO.Path]::GetTempFileName()
        $run = @{
            FilePath = 'powershell.exe'
            ArgumentList = '-NoProfile', '-Command', '"irm https://claude.ai/install.ps1 | iex"'
            RedirectStandardOutput = $log
            RedirectStandardError = "$log.err"
            NoNewWindow = $true
            PassThru = $true
        }
        $job = Start-Process @run
        $null = $job.Handle
        $since = Get-Date
        while (-not $job.HasExited) {
            $s = [int]((Get-Date) - $since).TotalSeconds
            Write-Host ("`r  " + (Text "downloading and installing ... $s s " "wird geladen und installiert ... $s s ")) -NoNewline
            Start-Sleep -Milliseconds 500
        }
        Write-Host ''
        Update-Path
        if ($job.ExitCode -ne 0 -or -not (Find 'claude')) {
            Bad (Text 'Claude Code could not be installed:' 'Claude Code konnte nicht installiert werden:')
            Get-Content $log, "$log.err" | Out-Host
            Remove-Item $log, "$log.err"
            return
        }
        Remove-Item $log, "$log.err"
        Good (Text 'installed' 'installiert')
    }

    Step 3 (Text 'Check' 'Kontrolle')
    $claude = Find 'claude'
    if ((Split-Path $claude) -eq "$env:USERPROFILE\.local\bin") { Save-Path (Split-Path $claude) }
    $version = & $claude --version
    if ($LASTEXITCODE -ne 0) {
        Bad (Text "Claude Code does not start: $version" "Claude Code startet nicht: $version")
        return
    }
    Good "$version"
    Good ((Text 'ready after {0} s' 'fertig nach {0} s') -f [int]((Get-Date) - $began).TotalSeconds)

    Step 4 (Text 'Claude Code sets up Wisply' 'Claude Code richtet Wisply ein')
    Write-Host (Text '  Log in, trust the folder, answer the questions. Claude names each step (1 to 5).' '  Einloggen, dem Ordner vertrauen, Fragen beantworten. Claude nennt jeden Schritt (1 bis 5).')
    Write-Host (Text '  When the mouse moves by itself: hands off for a minute.' '  Bewegt sich die Maus von selbst: eine Minute nichts anfassen.')
    $language = ((Get-UICulture).EnglishName -split ' \(')[0]
    $goal = '/goal setup this up for me link: https://github.com/QDHShamiro/Wisply You may download wisply.exe from the ' +
        'releases of this repo and run its setup on this PC. Before each of the 5 steps in its README tell me which step ' +
        "it is and what happens, in $language. Done when wisply doctor says 0 problems."
    if ($env:WISPLY_NO_START) {
        Write-Host "  claude --model opus --effort xhigh `"$goal`""
        return
    }
    & $claude --model opus --effort xhigh $goal
}
