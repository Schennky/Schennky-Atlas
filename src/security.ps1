$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)

# Lecture seule : état de la protection du PC.
$Facts = [ordered]@{ errors = @() }

function Try-Read($Name, [scriptblock]$Read) {
    try { & $Read } catch { $script:Facts.errors += "$Name : $($_.Exception.Message)" }
}

Try-Read 'Antivirus' {
    $Facts.antivirus = @(Get-CimInstance -Namespace root\SecurityCenter2 -ClassName AntiVirusProduct -OperationTimeoutSec 10 | ForEach-Object {
        $State = [int]$_.productState
        [ordered]@{ name = "$($_.displayName)"; enabled = [bool](($State -band 0x1000) -ne 0); upToDate = [bool](($State -band 0x10) -eq 0) }
    })
}

Try-Read 'Microsoft Defender' {
    $Mp = Get-MpComputerStatus
    $Facts.defender = [ordered]@{
        running = [bool]$Mp.AMServiceEnabled
        mode = "$($Mp.AMRunningMode)"
        realTime = [bool]$Mp.RealTimeProtectionEnabled
        signatureAgeDays = [int]$Mp.AntivirusSignatureAge
        tamperProtected = [bool]$Mp.IsTamperProtected
    }
}

Try-Read 'Pare-feu' {
    $Facts.firewall = @(Get-NetFirewallProfile -PolicyStore ActiveStore | ForEach-Object {
        [ordered]@{ name = "$($_.Name)"; enabled = [bool]($_.Enabled -eq 'True' -or $_.Enabled -eq 1) }
    })
}

Try-Read 'BitLocker' {
    $Drive = "$env:SystemDrive"
    $Value = (New-Object -ComObject Shell.Application).NameSpace("$Drive\").Self.ExtendedProperty('System.Volume.BitLockerProtection')
    if ($null -ne $Value) { $Facts.bitlocker = [int]$Value }
}

Try-Read 'TPM' {
    $Tpm = Get-CimInstance -Namespace root\cimv2\security\microsofttpm -ClassName Win32_Tpm -OperationTimeoutSec 10 -ErrorAction SilentlyContinue
    if ($Tpm) {
        $Facts.tpm = [ordered]@{ present = $true; enabled = [bool]$Tpm.IsEnabled_InitialValue; version = "$($Tpm.SpecVersion)".Split(',')[0].Trim() }
    } else {
        $Device = @(Get-CimInstance Win32_PnPEntity -Filter "Service='TPM'" -OperationTimeoutSec 10) | Select-Object -First 1
        $Version = if ("$($Device.Name)" -match '(\d\.\d)') { $Matches[1] } else { '' }
        $Facts.tpm = [ordered]@{ present = [bool]$Device; enabled = $null; version = $Version }
    }
}

Try-Read 'Mises à jour' {
    $Searcher = (New-Object -ComObject Microsoft.Update.Session).CreateUpdateSearcher()
    $Count = $Searcher.GetTotalHistoryCount()
    if ($Count -gt 0) {
        $Last = $Searcher.QueryHistory(0, [Math]::Min($Count, 50)) | Where-Object { $_.ResultCode -eq 2 -and $_.Operation -eq 1 } |
            Sort-Object Date -Descending | Select-Object -First 1
        if ($Last) { $Facts.lastUpdateDays = [int]((Get-Date).ToUniversalTime() - $Last.Date).TotalDays }
    }
}

Try-Read 'Comptes' {
    $Identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $Facts.adminMember = [bool]($Identity.Groups | Where-Object { $_.Value -eq 'S-1-5-32-544' })
    $Guest = Get-LocalUser | Where-Object { $_.SID.Value -like '*-501' }
    if ($Guest) { $Facts.guestEnabled = [bool]$Guest.Enabled }
}

ConvertTo-Json -InputObject $Facts -Depth 5 -Compress
