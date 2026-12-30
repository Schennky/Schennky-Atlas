$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)

# Lecture seule : configuration réseau, puis quelques pings et résolutions DNS de mesure.
$Facts = [ordered]@{ errors = @() }

function Try-Read($Name, [scriptblock]$Read) {
    try { & $Read } catch { $script:Facts.errors += "$Name : $($_.Exception.Message)" }
}

Try-Read 'Cartes réseau' {
    $Route = Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue |
        Sort-Object { $_.RouteMetric + $_.InterfaceMetric } | Select-Object -First 1
    if ($Route) {
        $Facts.gateway = "$($Route.NextHop)"
        $Facts.activeIndex = [int]$Route.InterfaceIndex
    }
    $Facts.adapters = @(Get-NetAdapter -Physical | Where-Object Status -eq 'Up' | ForEach-Object {
        $Key = "HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\$($_.InterfaceGuid)"
        $Static = "$((Get-ItemProperty $Key -Name NameServer -ErrorAction SilentlyContinue).NameServer)"
        [ordered]@{
            index = [int]$_.ifIndex
        guid = "$($_.InterfaceGuid)"
            name = "$($_.Name)"
            description = "$($_.InterfaceDescription)"
            wifi = [bool]("$($_.PhysicalMediaType)" -match '802\.11' -or "$($_.NdisPhysicalMedium)" -eq '9')
            linkMbps = [uint64]($_.ReceiveLinkSpeed / 1000000)
            dns = @((Get-DnsClientServerAddress -InterfaceIndex $_.ifIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue).ServerAddresses)
            staticDns = @($Static -split '[,\s]+' | Where-Object { $_ })
        }
    })
    $Facts.vpn = @(Get-NetAdapter | Where-Object { $_.Status -eq 'Up' -and $_.InterfaceDescription -match 'VPN|WireGuard|TAP-|OpenVPN|Tailscale|ZeroTier|NordLynx' } |
        ForEach-Object { "$($_.InterfaceDescription)" })
}

Try-Read 'Wi-Fi' {
    $Lines = netsh wlan show interfaces 2>$null
    $Wifi = [ordered]@{}
    foreach ($Line in $Lines) {
        if ($Line -notmatch '^\s*([^:]+?)\s*:\s*(.+)$') { continue }
        $Key = $Matches[1].Trim(); $Value = $Matches[2].Trim()
        switch -Regex ($Key) {
            '^(SSID)$' { $Wifi.ssid = $Value }
            '^(Signal)$' { $Wifi.signal = [int]($Value -replace '[^\d]', '') }
            '^(Channel|Canal)$' { $Wifi.channel = [int]($Value -replace '[^\d]', '') }
            '^(Radio type|Type de radio)$' { $Wifi.radio = $Value }
            '^(Band|Bande)$' { $Wifi.band = $Value }
            '^(Receive rate \(Mbps\)|Réception \(Mbits/s\)|Vitesse de réception \(Mbits/s\))$' { $Wifi.rxMbps = [int]($Value -replace '[^\d].*$', '') }
        }
    }
    if ($Wifi.Contains('signal')) { $Facts.wifi = $Wifi }
}

Try-Read 'Latence' {
    $Targets = @()
    if ($Facts.gateway -and $Facts.gateway -ne '0.0.0.0') { $Targets += [ordered]@{ label = 'Box / routeur'; host = $Facts.gateway } }
    $Targets += [ordered]@{ label = 'Cloudflare'; host = '1.1.1.1' }
    $Targets += [ordered]@{ label = 'Google'; host = '8.8.8.8' }
    $Ping = New-Object System.Net.NetworkInformation.Ping
    $Facts.pings = @(foreach ($Target in $Targets) {
        $Samples = @(1..12 | ForEach-Object {
            try {
                $Reply = $Ping.Send($Target.host, 1000)
                if ($Reply.Status -eq 'Success') { [int]$Reply.RoundtripTime } else { -1 }
            } catch { -1 }
            Start-Sleep -Milliseconds 80
        })
        [ordered]@{ label = $Target.label; host = $Target.host; samples = $Samples }
    })
}

Try-Read 'DNS' {
    $Domains = 'www.microsoft.com', 'store.steampowered.com', 'www.epicgames.com', 'discord.com', 'www.youtube.com', 'www.twitch.tv'
    $Active = $Facts.adapters | Where-Object { $_.index -eq $Facts.activeIndex } | Select-Object -First 1
    $Servers = @()
    foreach ($Server in @($Active.dns) | Select-Object -First 1) { $Servers += [ordered]@{ label = 'DNS actuel'; host = $Server } }
    $Servers += [ordered]@{ label = 'Cloudflare'; host = '1.1.1.1' }
    $Servers += [ordered]@{ label = 'Google'; host = '8.8.8.8' }
    $Servers += [ordered]@{ label = 'Quad9'; host = '9.9.9.9' }
    $Facts.dnsTimes = @(foreach ($Server in $Servers) {
        $Samples = @(foreach ($Domain in $Domains) {
            $Watch = [Diagnostics.Stopwatch]::StartNew()
            try {
                Resolve-DnsName -Name $Domain -Server $Server.host -Type A -DnsOnly -NoHostsFile -QuickTimeout -ErrorAction Stop | Out-Null
                [int]$Watch.ElapsedMilliseconds
            } catch { -1 }
        })
        [ordered]@{ label = $Server.label; host = $Server.host; samples = $Samples }
    })
}

ConvertTo-Json -InputObject $Facts -Depth 5 -Compress
