$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)

# Lecture seule : journaux d'événements, charge actuelle et santé des disques.
$Facts = [ordered]@{ errors = @() }
$Since = (Get-Date).AddDays(-30)

function Try-Read($Name, [scriptblock]$Read) {
    try { & $Read } catch { $script:Facts.errors += "$Name : $($_.Exception.Message)" }
}

function Read-Events([hashtable]$Filter) {
    $Filter.StartTime = $Since
    @(Get-WinEvent -FilterHashtable $Filter -MaxEvents 500 -ErrorAction SilentlyContinue)
}

function Summary($Events, [scriptblock]$Detail) {
    $List = @($Events | Where-Object { $_ })
    $Out = [ordered]@{ count = $List.Count; lastDaysAgo = $null; details = @() }
    if ($List.Count -gt 0) {
        $Out.lastDaysAgo = [int]((Get-Date) - $List[0].TimeCreated).TotalDays
        if ($Detail) { $Out.details = @($List | ForEach-Object $Detail | Where-Object { $_ } | Select-Object -Unique -First 5) }
    }
    $Out
}

Try-Read 'Démarrage' {
    $Os = Get-CimInstance Win32_OperatingSystem -OperationTimeoutSec 10
    $Facts.uptimeHours = [int]((Get-Date) - $Os.LastBootUpTime).TotalHours
    $Facts.memoryTotalKb = [uint64]$Os.TotalVisibleMemorySize
    $Facts.memoryFreeKb = [uint64]$Os.FreePhysicalMemory
    $Facts.commitTotalKb = [uint64]$Os.TotalVirtualMemorySize
    $Facts.commitFreeKb = [uint64]$Os.FreeVirtualMemory
}

Try-Read 'Écrans bleus' {
    $Facts.bugchecks = Summary (Read-Events @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-WER-SystemErrorReporting'; Id = 1001 }) {
        if ($_.Properties.Count -gt 0) { "$($_.Properties[0].Value)".Split(' ')[0] }
    }
}

Try-Read 'Arrêts inattendus' {
    $Facts.unexpectedShutdowns = Summary (Read-Events @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-Kernel-Power'; Id = 41 }) $null
}

Try-Read 'Erreurs matérielles (WHEA)' {
    $Facts.whea = Summary (Read-Events @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-WHEA-Logger'; Level = 1, 2, 3 }) {
        "Événement $($_.Id)"
    }
}

Try-Read 'Pilote graphique' {
    $Facts.gpuResets = Summary (Read-Events @{ LogName = 'System'; ProviderName = 'Display'; Id = 4101 }) {
        if ($_.Properties.Count -gt 0) { "$($_.Properties[0].Value)" }
    }
}

Try-Read 'Erreurs disque' {
    $Facts.diskErrors = Summary (Read-Events @{ LogName = 'System'; ProviderName = 'disk', 'Ntfs', 'stornvme', 'storahci'; Level = 1, 2, 3; Id = 7, 11, 51, 55, 98, 129, 153 }) {
        "$($_.ProviderName) $($_.Id)"
    }
}

Try-Read 'Plantages d''applications' {
    $Crashes = Read-Events @{ LogName = 'Application'; ProviderName = 'Application Error'; Id = 1000 }
    $Hangs = Read-Events @{ LogName = 'Application'; ProviderName = 'Application Hang'; Id = 1002 }
    $Facts.appCrashes = @(@($Crashes) + @($Hangs) | Where-Object { $_.Properties.Count -gt 0 } |
        Group-Object { "$($_.Properties[0].Value)" } | Sort-Object Count -Descending | Select-Object -First 6 | ForEach-Object {
            [ordered]@{ name = $_.Name; count = $_.Count }
        })
}

Try-Read 'Processus' {
    $Facts.topMemory = @(Get-Process | Group-Object ProcessName | ForEach-Object {
        [ordered]@{ name = $_.Name; value = [uint64](($_.Group | Measure-Object WorkingSet64 -Sum).Sum / 1MB) }
    } | Sort-Object { $_.value } -Descending | Select-Object -First 6)
    $Cores = [Environment]::ProcessorCount
    Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -OperationTimeoutSec 10 | Out-Null
    Start-Sleep -Milliseconds 700
    $Perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -OperationTimeoutSec 10 | Where-Object { $_.Name -notin '_Total', 'Idle' }
    $Facts.topCpu = @($Perf | Group-Object { $_.Name -replace '#\d+$', '' } | ForEach-Object {
        [ordered]@{ name = $_.Name; value = [uint64](($_.Group | Measure-Object PercentProcessorTime -Sum).Sum / $Cores) }
    } | Sort-Object { $_.value } -Descending | Select-Object -First 6)
    $Total = Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'" -OperationTimeoutSec 10
    $Facts.cpuLoad = [int]$Total.PercentProcessorTime
}

Try-Read 'Santé des disques' {
    $Facts.diskHealth = @(Get-PhysicalDisk | ForEach-Object {
        $Disk = [ordered]@{ name = "$($_.FriendlyName)"; health = "$($_.HealthStatus)"; status = "$(@($_.OperationalStatus) -join ', ')"; temperature = $null; wear = $null; readErrors = $null }
        $Counters = $_ | Get-StorageReliabilityCounter -ErrorAction SilentlyContinue
        if ($Counters) {
            $Disk.temperature = $Counters.Temperature
            $Disk.wear = $Counters.Wear
            $Disk.readErrors = $Counters.ReadErrorsUncorrected
        }
        $Disk
    })
}

Try-Read 'Températures' {
    $Zones = Get-CimInstance -Namespace root\wmi -ClassName MSAcpi_ThermalZoneTemperature -OperationTimeoutSec 10 -ErrorAction SilentlyContinue
    $Facts.thermalZones = @($Zones | ForEach-Object { [int](($_.CurrentTemperature / 10) - 273.15) } | Where-Object { $_ -gt 0 -and $_ -lt 150 })
}

Try-Read 'Vidages mémoire' {
    $Dir = Join-Path $env:SystemRoot 'Minidump'
    if (Test-Path $Dir) { $Facts.minidumps = @(Get-ChildItem $Dir -Filter *.dmp -ErrorAction Stop).Count }
}

ConvertTo-Json -InputObject $Facts -Depth 5 -Compress
