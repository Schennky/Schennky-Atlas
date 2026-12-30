$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)

# Lecture seule : ce script ne fait que des requêtes CIM / Get-* / Test-Path.
$Facts = [ordered]@{ errors = @() }

function Try-Read($Name, [scriptblock]$Read) {
    try { & $Read } catch { $script:Facts.errors += "$Name : $($_.Exception.Message)" }
}

Try-Read 'Droits' {
    $Principal = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
    $Facts.isAdmin = $Principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

Try-Read 'Windows' {
    $Os = Get-CimInstance Win32_OperatingSystem -OperationTimeoutSec 10
    $Facts.os = [ordered]@{ caption = $Os.Caption; version = $Os.Version; build = [int]$Os.BuildNumber }
    $Facts.systemDrive = $Os.SystemDrive
}

Try-Read 'Ordinateur' {
    $Cs = Get-CimInstance Win32_ComputerSystem -OperationTimeoutSec 10
    $Facts.ramTotal = [uint64]$Cs.TotalPhysicalMemory
    $Facts.pagefileAuto = [bool]$Cs.AutomaticManagedPagefile
    $Facts.laptop = [bool]($Cs.PCSystemType -eq 2)
}

Try-Read 'CPU' {
    $Facts.cpus = @(Get-CimInstance Win32_Processor -OperationTimeoutSec 10 | ForEach-Object {
        [ordered]@{ name = $_.Name.Trim(); cores = [int]$_.NumberOfCores; threads = [int]$_.NumberOfLogicalProcessors; maxClock = [int]$_.MaxClockSpeed }
    })
}

Try-Read 'Mémoire' {
    $Facts.memory = @(Get-CimInstance Win32_PhysicalMemory -OperationTimeoutSec 10 | ForEach-Object {
        [ordered]@{ capacity = [uint64]$_.Capacity; speed = [int]$_.Speed; configured = [int]$_.ConfiguredClockSpeed; kind = [int]$_.SMBIOSMemoryType; slot = "$($_.DeviceLocator)"; bank = "$($_.BankLabel)"; part = "$($_.PartNumber)".Trim() }
    })
}

Try-Read 'BIOS' {
    $Bios = Get-CimInstance Win32_BIOS -OperationTimeoutSec 10
    $Board = Get-CimInstance Win32_BaseBoard -OperationTimeoutSec 10
    $Facts.bios = [ordered]@{
        version = "$($Bios.SMBIOSBIOSVersion)"; vendor = "$($Bios.Manufacturer)"
        ageDays = if ($Bios.ReleaseDate) { [int]((Get-Date) - $Bios.ReleaseDate).TotalDays } else { $null }
        board = "$($Board.Manufacturer) $($Board.Product)".Trim()
    }
}

Try-Read 'Périphériques' {
    $Facts.deviceErrors = @(Get-CimInstance Win32_PnPEntity -Filter 'ConfigManagerErrorCode<>0' -OperationTimeoutSec 10 | ForEach-Object {
        [ordered]@{ name = "$($_.Name)"; code = [int]$_.ConfigManagerErrorCode; class = "$($_.PNPClass)" }
    })
}

Try-Read 'Utilisateur' {
    $Facts.userSid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
}

Try-Read 'GPU' {
    $Facts.gpus = @(Get-CimInstance Win32_VideoController -OperationTimeoutSec 10 | ForEach-Object {
        $Age = $null
        if ($_.DriverDate) { $Age = [int]((Get-Date) - $_.DriverDate).TotalDays }
        $Link = @{}
        if ($_.PNPDeviceID) {
            Get-PnpDeviceProperty -InstanceId $_.PNPDeviceID -KeyName DEVPKEY_PciDevice_CurrentLinkWidth, DEVPKEY_PciDevice_MaxLinkWidth, DEVPKEY_PciDevice_CurrentLinkSpeed, DEVPKEY_PciDevice_MaxLinkSpeed -ErrorAction SilentlyContinue |
                ForEach-Object { if ($null -ne $_.Data) { $Link[$_.KeyName] = [int]$_.Data } }
        }
        [ordered]@{
            name = "$($_.Name)"; driverVersion = "$($_.DriverVersion)"; driverAgeDays = $Age
            currentRefresh = [int]$_.CurrentRefreshRate; maxRefresh = [int]$_.MaxRefreshRate
            width = [int]$_.CurrentHorizontalResolution; height = [int]$_.CurrentVerticalResolution
            linkWidth = $Link['DEVPKEY_PciDevice_CurrentLinkWidth']; maxLinkWidth = $Link['DEVPKEY_PciDevice_MaxLinkWidth']
            linkGen = $Link['DEVPKEY_PciDevice_CurrentLinkSpeed']; maxLinkGen = $Link['DEVPKEY_PciDevice_MaxLinkSpeed']
        }
    })
}

Try-Read 'Volumes' {
    $Facts.volumes = @(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' -OperationTimeoutSec 10 | Where-Object { $_.Size -gt 0 } | ForEach-Object {
        [ordered]@{ id = $_.DeviceID; free = [uint64]$_.FreeSpace; size = [uint64]$_.Size }
    })
}

Try-Read 'Disques' {
    $Facts.disks = @(Get-PhysicalDisk | ForEach-Object {
        [ordered]@{ number = "$($_.DeviceId)"; name = "$($_.FriendlyName)"; media = "$($_.MediaType)"; bus = "$($_.BusType)" }
    })
    $Letter = "$($Facts.systemDrive)".TrimEnd(':')
    if ($Letter) { $Facts.systemDisk = "$((Get-Partition -DriveLetter $Letter).DiskNumber)" }
}

Try-Read 'Redémarrage en attente' {
    $Facts.pendingReboot = (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending') -or
        (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired')
}

Try-Read 'Sécurité basée sur la virtualisation' {
    $Dg = Get-CimInstance -Namespace root\Microsoft\Windows\DeviceGuard -ClassName Win32_DeviceGuard -OperationTimeoutSec 10
    $Facts.vbsRunning = [bool]($Dg.VirtualizationBasedSecurityStatus -eq 2)
    $Facts.hvciRunning = [bool](@($Dg.SecurityServicesRunning) -contains 2)
}

ConvertTo-Json -InputObject $Facts -Depth 5 -Compress
