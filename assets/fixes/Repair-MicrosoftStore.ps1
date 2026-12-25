#requires -version 5.1
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [string]$LogDirectory = "$env:ProgramData\AnalizerX\MicrosoftStoreRepair",
    [ValidateRange(5, 120)]
    [int]$TimeoutMinutes = 30,
    [ValidateRange(0, 5)]
    [int]$RetryCount = 3,
    [switch]$DiagnoseOnly,
    [switch]$DeepRepair,
    [switch]$ResetCache,
    [switch]$SkipLaunchCheck,
    [switch]$NoElevation
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'
$script:OriginalBoundParameters = @{} + $PSBoundParameters

$script:StoreProductId = '9WZDNCRFJBMP'
$script:StorePackageName = 'Microsoft.WindowsStore'
$script:StorePackageFamilyName = 'Microsoft.WindowsStore_8wekyb3d8bbwe'
$script:StorePurchaseProductId = '9NBLGGH4LS1F'
$script:StorePurchasePackageName = 'Microsoft.StorePurchaseApp'
$script:RebootRequired = $false
$script:LaunchCheckSkipped = $false
$script:Warnings = New-Object System.Collections.Generic.List[string]
$script:Actions = New-Object System.Collections.Generic.List[string]
$script:Errors = New-Object System.Collections.Generic.List[string]
$script:StartedAt = [DateTimeOffset]::Now

function Test-IsAdministrator {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Quote-ProcessArgument {
    param([string]$Value)
    return '"' + $Value.Replace('"', '\"') + '"'
}

function Restart-Elevated {
    $powershell = Join-Path $PSHOME 'powershell.exe'
    $arguments = New-Object System.Collections.Generic.List[string]
    $arguments.Add('-NoProfile')
    $arguments.Add('-ExecutionPolicy')
    $arguments.Add('Bypass')
    $arguments.Add('-File')
    $arguments.Add((Quote-ProcessArgument $PSCommandPath))
    $arguments.Add('-LogDirectory')
    $arguments.Add((Quote-ProcessArgument $LogDirectory))
    $arguments.Add('-TimeoutMinutes')
    $arguments.Add($TimeoutMinutes.ToString([Globalization.CultureInfo]::InvariantCulture))
    $arguments.Add('-RetryCount')
    $arguments.Add($RetryCount.ToString([Globalization.CultureInfo]::InvariantCulture))

    foreach ($switchName in @('DiagnoseOnly', 'DeepRepair', 'ResetCache', 'SkipLaunchCheck')) {
        if ($script:OriginalBoundParameters.ContainsKey($switchName) -and $script:OriginalBoundParameters[$switchName]) {
            $arguments.Add("-$switchName")
        }
    }

    $process = Start-Process -FilePath $powershell -Verb RunAs -ArgumentList ($arguments -join ' ') -Wait -PassThru
    exit $process.ExitCode
}

if (-not (Test-IsAdministrator)) {
    if ($NoElevation) {
        throw 'Требуются права администратора. Запустите PowerShell от имени администратора или уберите -NoElevation.'
    }
    Restart-Elevated
}

if (-not (Test-Path -LiteralPath $LogDirectory)) {
    New-Item -Path $LogDirectory -ItemType Directory -Force | Out-Null
}

$runId = [DateTimeOffset]::Now.ToString('yyyyMMdd_HHmmss')
$script:LogPath = Join-Path $LogDirectory "store-repair-$runId.log"
$script:ResultPath = Join-Path $LogDirectory "store-repair-$runId.json"

function Write-RepairLog {
    param(
        [ValidateSet('INFO', 'WARN', 'ERROR', 'OK')]
        [string]$Level,
        [string]$Message
    )

    $line = '{0:o} [{1}] {2}' -f [DateTimeOffset]::Now, $Level, $Message
    [IO.File]::AppendAllText($script:LogPath, $line + [Environment]::NewLine, [Text.Encoding]::UTF8)
    Write-Host $line
}

function Add-Warning {
    param([string]$Message)
    $script:Warnings.Add($Message)
    Write-RepairLog -Level WARN -Message $Message
}

function Add-Action {
    param([string]$Message)
    $script:Actions.Add($Message)
    Write-RepairLog -Level OK -Message $Message
}

function Add-RepairError {
    param([string]$Message)
    $script:Errors.Add($Message)
    Write-RepairLog -Level ERROR -Message $Message
}

function Invoke-NativeProcess {
    param(
        [Parameter(Mandatory = $true)]
        [string]$FilePath,
        [Parameter(Mandatory = $true)]
        [string]$Arguments,
        [int[]]$SuccessExitCodes = @(0)
    )

    Write-RepairLog -Level INFO -Message "Запуск: $FilePath $Arguments"
    $process = Start-Process -FilePath $FilePath -ArgumentList $Arguments -Wait -PassThru -WindowStyle Hidden
    if ($SuccessExitCodes -notcontains $process.ExitCode) {
        throw "$FilePath завершился с кодом $($process.ExitCode)."
    }
    return $process.ExitCode
}

function Get-StorePackage {
    return Get-AppxPackage -Name $script:StorePackageName -ErrorAction SilentlyContinue |
        Sort-Object Version -Descending |
        Select-Object -First 1
}

function Get-AllUsersStorePackage {
    return Get-AppxPackage -AllUsers -Name $script:StorePackageName -ErrorAction SilentlyContinue |
        Sort-Object Version -Descending |
        Select-Object -First 1
}

function Test-PackageHealthy {
    param($Package)

    if ($null -eq $Package) {
        return $false
    }
    if ([string]$Package.Status -ne 'Ok') {
        Add-Warning "Статус пакета Store: $($Package.Status)."
        return $false
    }
    if ([string]::IsNullOrWhiteSpace([string]$Package.InstallLocation)) {
        Add-Warning 'У Store отсутствует InstallLocation.'
        return $false
    }
    $manifest = Join-Path $Package.InstallLocation 'AppxManifest.xml'
    if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) {
        Add-Warning "Не найден manifest Store: $manifest"
        return $false
    }
    return $true
}

function Test-StorePurchasePackageHealthy {
    param($Package)

    if ($null -eq $Package -or [string]$Package.Status -ne 'Ok') {
        return $false
    }
    if ([string]::IsNullOrWhiteSpace([string]$Package.InstallLocation)) {
        return $false
    }
    return Test-Path -LiteralPath (Join-Path $Package.InstallLocation 'AppxManifest.xml') -PathType Leaf
}

function Repair-ServiceInfrastructure {
    $specifications = @(
        [pscustomobject]@{ Name = 'InstallService'; Start = 3; StartMode = 'Manual'; Reboot = $false; MustStart = $true },
        [pscustomobject]@{ Name = 'LicenseManager'; Start = 3; StartMode = 'Manual'; Reboot = $false; MustStart = $true },
        [pscustomobject]@{ Name = 'wuauserv'; Start = 3; StartMode = 'Manual'; Reboot = $false; MustStart = $true },
        [pscustomobject]@{ Name = 'ClipSVC'; Start = 3; StartMode = 'Manual'; Reboot = $true; MustStart = $true },
        [pscustomobject]@{ Name = 'mpssvc'; Start = 2; StartMode = 'Automatic'; Reboot = $true; MustStart = $true },
        [pscustomobject]@{ Name = 'AppXSvc'; Start = 3; StartMode = 'Manual'; Reboot = $true; MustStart = $true },
        [pscustomobject]@{ Name = 'DoSvc'; Start = 2; StartMode = 'Automatic'; Reboot = $false; MustStart = $true },
        [pscustomobject]@{ Name = 'BITS'; Start = 2; StartMode = 'Automatic'; Reboot = $false; MustStart = $true },
        [pscustomobject]@{ Name = 'StateRepository'; Start = $null; StartMode = $null; Reboot = $false; MustStart = $true }
    )

    $missing = New-Object System.Collections.Generic.List[string]
    foreach ($specification in $specifications) {
        $registryPath = "HKLM:\SYSTEM\CurrentControlSet\Services\$($specification.Name)"
        $service = Get-Service -Name $specification.Name -ErrorAction SilentlyContinue
        if ($null -eq $service -or -not (Test-Path -LiteralPath $registryPath)) {
            $missing.Add($specification.Name)
            Add-RepairError "Служба $($specification.Name) или ее registry-ключ отсутствует."
            continue
        }

        $currentStart = (Get-ItemProperty -LiteralPath $registryPath -Name Start -ErrorAction SilentlyContinue).Start
        Write-RepairLog -Level INFO -Message "Служба $($specification.Name): Status=$($service.Status), Start=$currentStart."

        $isDisabled = $null -eq $currentStart -or [int]$currentStart -eq 4
        if ($null -ne $specification.Start -and $isDisabled) {
            if ($DiagnoseOnly) {
                Add-Warning "Служба $($specification.Name) отключена; требуется Start=$($specification.Start)."
            }
            elseif ($PSCmdlet.ShouldProcess($specification.Name, "Set-Service StartupType $($specification.StartMode)")) {
                Set-ItemProperty -LiteralPath $registryPath -Name Start -Type DWord -Value $specification.Start
                Add-Action "Для $($specification.Name) установлен Start=$($specification.Start)."
                if ($specification.Reboot) {
                    $script:RebootRequired = $true
                }
            }
        }

        if ($specification.MustStart -and $service.Status -ne 'Running' -and -not $DiagnoseOnly) {
            try {
                Start-Service -Name $specification.Name -ErrorAction Stop
                Add-Action "Служба $($specification.Name) успешно запущена."
            }
            catch {
                Add-Warning "Служба $($specification.Name) не запустилась немедленно: $($_.Exception.Message)"
            }
        }
    }

    if ($missing.Count -gt 0 -and $DeepRepair -and -not $DiagnoseOnly) {
        Write-RepairLog -Level WARN -Message 'Обнаружены отсутствующие системные службы. Запускается DISM, затем SFC.'
        Invoke-NativeProcess -FilePath "$env:SystemRoot\System32\dism.exe" -Arguments '/Online /Cleanup-Image /RestoreHealth' -SuccessExitCodes @(0, 3010) | Out-Null
        Invoke-NativeProcess -FilePath "$env:SystemRoot\System32\sfc.exe" -Arguments '/scannow' -SuccessExitCodes @(0, 1, 2, 3) | Out-Null
        $script:RebootRequired = $true
        Add-Action 'DISM и SFC завершены. После перезагрузки необходимо повторно запустить скрипт.'
    }

    return @($missing)
}

function Wait-WinRtOperation {
    param(
        [Parameter(Mandatory = $true)]
        $Operation,
        [Parameter(Mandatory = $true)]
        [TimeSpan]$Timeout,
        [Parameter(Mandatory = $true)]
        [string]$Name,
        [Parameter(Mandatory = $true)]
        [Type]$ResultType
    )

    $asTaskDefinition = [System.WindowsRuntimeSystemExtensions].GetMethods() |
        Where-Object {
            $_.Name -eq 'AsTask' -and
            $_.IsGenericMethodDefinition -and
            $_.GetGenericArguments().Count -eq 1 -and
            $_.GetParameters().Count -eq 1
        } |
        Select-Object -First 1
    if ($null -eq $asTaskDefinition) {
        throw 'Не найден System.WindowsRuntimeSystemExtensions.AsTask<TResult>.'
    }

    $asTask = $asTaskDefinition.MakeGenericMethod(@($ResultType))
    $task = $asTask.Invoke($null, @($Operation))
    if (-not $task.Wait($Timeout)) {
        throw "$Name превысил timeout $($Timeout.TotalMinutes) мин."
    }
    if ($task.IsCanceled) {
        throw "$Name был отменен."
    }
    if ($task.IsFaulted) {
        $exception = $task.Exception.Flatten().InnerExceptions | Select-Object -First 1
        throw "$Name завершился с ошибкой: $($exception.Message)"
    }
    Write-Output -NoEnumerate $task.Result
}

function New-AppInstallManager {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    $type = [Type]::GetType(
        'Windows.ApplicationModel.Store.Preview.InstallControl.AppInstallManager, Windows.ApplicationModel.Store.Preview, ContentType=WindowsRuntime',
        $true
    )
    return [Activator]::CreateInstance($type)
}

function Find-PendingStoreInstall {
    param(
        $Manager,
        [string]$ProductId
    )

    $collections = @($Manager.AppInstallItems, $Manager.AppInstallItemsWithGroupSupport)
    foreach ($collection in $collections) {
        if ($null -eq $collection) { continue }
        foreach ($item in $collection) {
            if ([string]::Equals([string]$item.ProductId, $ProductId, [StringComparison]::OrdinalIgnoreCase)) {
                return $item
            }
        }
    }
    return $null
}

function Wait-AppInstallItem {
    param(
        [Parameter(Mandatory = $true)]
        $Item,
        [TimeSpan]$Timeout,
        [int]$MaximumRetries,
        [string]$DisplayName
    )

    $deadline = [DateTimeOffset]::Now.Add($Timeout)
    $retries = 0
    $lastState = ''
    $lastPercent = -1

    while ([DateTimeOffset]::Now -lt $deadline) {
        $status = $Item.GetCurrentStatus()
        $state = [string]$status.InstallState
        $percent = [Math]::Round([double]$status.PercentComplete, 1)
        if ($state -ne $lastState -or $percent -ne $lastPercent) {
            Write-RepairLog -Level INFO -Message "$DisplayName install: State=$state, Percent=$percent."
            $lastState = $state
            $lastPercent = $percent
        }

        switch ($state) {
            'Completed' { return }
            'Error' {
                if ($retries -ge $MaximumRetries) {
                    throw "Store install завершился с ошибкой $($status.ErrorCode) после $retries повторов."
                }
                $retries++
                Write-RepairLog -Level WARN -Message "Повтор $retries после ошибки $($status.ErrorCode)."
                $Item.Restart()
            }
            'Canceled' {
                if ($retries -ge $MaximumRetries) {
                    throw "Store install отменен после $retries повторов."
                }
                $retries++
                $Item.Restart()
            }
            'Paused' { $Item.Restart() }
            'PausedLowBattery' { Add-Warning 'Установка приостановлена из-за низкого заряда батареи.' }
            'PausedWiFiRecommended' { $Item.Restart() }
            'PausedWiFiRequired' { Add-Warning 'Для продолжения установки требуется Wi-Fi.' }
            'ReadyToDownload' { $Item.Restart() }
        }
        Start-Sleep -Seconds 2
    }
    throw "Store install превысил timeout $($Timeout.TotalMinutes) мин."
}

function Install-StoreProduct {
    param(
        [string]$ProductId = $script:StoreProductId,
        [string]$DisplayName = 'Microsoft Store'
    )

    Write-RepairLog -Level INFO -Message "Запуск dependency install для $DisplayName, ProductId=$ProductId."
    $manager = New-AppInstallManager
    $item = Find-PendingStoreInstall -Manager $manager -ProductId $ProductId

    if ($null -eq $item) {
        $allowedOperation = $manager.GetIsAppAllowedToInstallAsync($ProductId)
        $allowed = Wait-WinRtOperation -Operation $allowedOperation -Timeout ([TimeSpan]::FromMinutes(2)) -Name 'GetIsAppAllowedToInstallAsync' -ResultType ([bool])
        if (-not $allowed) {
            throw "Microsoft Store Install Agent запретил установку ProductId $ProductId. Проверьте регион, политики Store и доступ в Интернет."
        }

        $optionsType = [Type]::GetType(
            'Windows.ApplicationModel.Store.Preview.InstallControl.AppInstallOptions, Windows.ApplicationModel.Store.Preview, ContentType=WindowsRuntime',
            $true
        )
        $options = [Activator]::CreateInstance($optionsType)
        $toastType = [Type]::GetType(
            'Windows.ApplicationModel.Store.Preview.InstallControl.AppInstallationToastNotificationMode, Windows.ApplicationModel.Store.Preview, ContentType=WindowsRuntime',
            $true
        )
        $options.CompletedInstallToastNotificationMode = [Enum]::Parse($toastType, 'NoToast')

        $operation = $manager.StartProductInstallAsync(
            $ProductId,
            '',
            'GarrisonAppInstaller',
            'StoreRepair.0',
            $options
        )
        $appInstallItemType = [Type]::GetType(
            'Windows.ApplicationModel.Store.Preview.InstallControl.AppInstallItem, Windows.ApplicationModel.Store.Preview, ContentType=WindowsRuntime',
            $true
        )
        $resultType = [System.Collections.Generic.IReadOnlyList`1].MakeGenericType(@($appInstallItemType))
        $collectionType = [System.Collections.Generic.IReadOnlyCollection`1].MakeGenericType(@($appInstallItemType))
        $items = Wait-WinRtOperation -Operation $operation -Timeout ([TimeSpan]::FromMinutes(2)) -Name 'StartProductInstallAsync' -ResultType $resultType
        if ($null -eq $items) {
            throw 'Install Agent вернул null вместо списка AppInstallItem.'
        }
        $countProperty = $collectionType.GetProperty('Count')
        $itemProperty = $resultType.GetProperty('Item')
        $itemCount = [int]$countProperty.GetValue($items, $null)
        if ($itemCount -eq 0) {
            throw 'Install Agent не вернул ни одного AppInstallItem.'
        }
        $item = $itemProperty.GetValue($items, @(0))
        try { $manager.MoveToFrontOfDownloadQueue($ProductId, 'StoreRepair.0') } catch { Add-Warning "MoveToFrontOfDownloadQueue: $($_.Exception.Message)" }
    }
    else {
        Write-RepairLog -Level INFO -Message 'Найдена существующая операция установки Store, она будет продолжена.'
    }

    Wait-AppInstallItem -Item $item -Timeout ([TimeSpan]::FromMinutes($TimeoutMinutes)) -MaximumRetries $RetryCount -DisplayName $DisplayName
    Add-Action "AppInstallManager завершил установку $DisplayName."
}

function Register-ExistingStorePackage {
    param($Package)

    if ($null -eq $Package -or [string]::IsNullOrWhiteSpace([string]$Package.InstallLocation)) {
        return $false
    }
    $manifest = Join-Path $Package.InstallLocation 'AppxManifest.xml'
    if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) {
        return $false
    }
    if ($PSCmdlet.ShouldProcess($manifest, 'Add-AppxPackage -Register')) {
        Add-AppxPackage -DisableDevelopmentMode -Register $manifest -ErrorAction Stop
        Add-Action "Store повторно зарегистрирован из $manifest."
    }
    return $true
}

function Reset-StoreCache {
    $wsreset = Join-Path $env:SystemRoot 'System32\wsreset.exe'
    if (-not (Test-Path -LiteralPath $wsreset -PathType Leaf)) {
        throw "Не найден $wsreset."
    }
    Invoke-NativeProcess -FilePath $wsreset -Arguments '' -SuccessExitCodes @(0) | Out-Null
    Add-Action 'Кэш Microsoft Store сброшен через wsreset.exe.'
}

function Test-StoreLaunch {
    $wasRunning = $null -ne (Get-Process -Name 'WinStore.App' -ErrorAction SilentlyContinue | Select-Object -First 1)
    Start-Process 'ms-windows-store://home'
    $deadline = [DateTimeOffset]::Now.AddSeconds(30)
    do {
        if (Get-Process -Name 'WinStore.App' -ErrorAction SilentlyContinue | Select-Object -First 1) {
            Add-Action 'Протокол ms-windows-store запустил WinStore.App.'
            return $true
        }
        Start-Sleep -Milliseconds 500
    } while ([DateTimeOffset]::Now -lt $deadline)

    if ($wasRunning) {
        Add-Warning 'Store был запущен до проверки, но WinStore.App больше не найден.'
    }
    else {
        Add-Warning 'Протокол ms-windows-store не запустил WinStore.App за 30 секунд.'
    }
    return $false
}

function Write-FinalResult {
    param(
        [bool]$Success,
        $Package,
        [bool]$LaunchVerified
    )

    $purchaseResultPackage = Get-AppxPackage -Name $script:StorePurchasePackageName -ErrorAction SilentlyContinue | Select-Object -First 1
    $serviceState = foreach ($name in @('InstallService', 'LicenseManager', 'wuauserv', 'ClipSVC', 'mpssvc', 'AppXSvc', 'DoSvc', 'BITS', 'StateRepository')) {
        $service = Get-Service -Name $name -ErrorAction SilentlyContinue
        $path = "HKLM:\SYSTEM\CurrentControlSet\Services\$name"
        $start = $null
        if (Test-Path -LiteralPath $path) {
            $start = (Get-ItemProperty -LiteralPath $path -Name Start -ErrorAction SilentlyContinue).Start
        }
        [ordered]@{
            name = $name
            exists = $null -ne $service
            status = if ($null -ne $service) { [string]$service.Status } else { $null }
            start = $start
        }
    }

    $result = [ordered]@{
        success = $Success
        diagnose_only = [bool]$DiagnoseOnly
        started_at = $script:StartedAt.ToString('o')
        completed_at = [DateTimeOffset]::Now.ToString('o')
        reboot_required = $script:RebootRequired
        store = [ordered]@{
            product_id = $script:StoreProductId
            package_family_name = $script:StorePackageFamilyName
            installed = $null -ne $Package
            package_full_name = if ($null -ne $Package) { [string]$Package.PackageFullName } else { $null }
            version = if ($null -ne $Package) { [string]$Package.Version } else { $null }
            status = if ($null -ne $Package) { [string]$Package.Status } else { $null }
            launch_verified = $LaunchVerified
            launch_check_skipped = $script:LaunchCheckSkipped
        }
        store_purchase_app = [ordered]@{
            product_id = $script:StorePurchaseProductId
            installed = $null -ne $purchaseResultPackage
            package_full_name = if ($null -ne $purchaseResultPackage) { [string]$purchaseResultPackage.PackageFullName } else { $null }
            version = if ($null -ne $purchaseResultPackage) { [string]$purchaseResultPackage.Version } else { $null }
            status = if ($null -ne $purchaseResultPackage) { [string]$purchaseResultPackage.Status } else { $null }
        }
        services = @($serviceState)
        actions = @($script:Actions)
        warnings = @($script:Warnings)
        errors = @($script:Errors)
        log_path = $script:LogPath
    }
    $json = $result | ConvertTo-Json -Depth 8
    [IO.File]::WriteAllText($script:ResultPath, $json, [Text.Encoding]::UTF8)
    Write-RepairLog -Level INFO -Message "Result: $script:ResultPath"
}

$exitCode = 1
$finalPackage = $null
$launchVerified = $false
try {
    Write-RepairLog -Level INFO -Message "Microsoft Store repair started. DiagnoseOnly=$DiagnoseOnly, DeepRepair=$DeepRepair."
    $missingServices = @(Repair-ServiceInfrastructure)

    if ($missingServices.Count -gt 0) {
        if ($DeepRepair -and -not $DiagnoseOnly) {
            throw "Отсутствующие службы: $($missingServices -join ', '). Выполнены DISM/SFC; перезагрузите Windows и повторите запуск."
        }
        throw "Отсутствующие службы: $($missingServices -join ', '). Повторите запуск с -DeepRepair."
    }

    $finalPackage = Get-StorePackage
    $healthy = Test-PackageHealthy -Package $finalPackage
    if (-not $healthy -and -not $DiagnoseOnly) {
        $allUsersPackage = Get-AllUsersStorePackage
        if ($null -ne $allUsersPackage) {
            try {
                Register-ExistingStorePackage -Package $allUsersPackage | Out-Null
                $finalPackage = Get-StorePackage
                $healthy = Test-PackageHealthy -Package $finalPackage
            }
            catch {
                Add-Warning "Повторная регистрация существующего Store не удалась: $($_.Exception.Message)"
            }
        }
    }

    if (-not $healthy -and -not $DiagnoseOnly) {
        if ($script:RebootRequired) {
            Add-Warning 'Изменены reboot-sensitive службы. Установка будет предпринята сейчас; при ошибке выполните перезагрузку и повторите запуск.'
        }
        Install-StoreProduct -ProductId $script:StoreProductId -DisplayName 'Microsoft Store'
        $deadline = [DateTimeOffset]::Now.AddMinutes(2)
        do {
            $finalPackage = Get-StorePackage
            if (Test-PackageHealthy -Package $finalPackage) { break }
            Start-Sleep -Seconds 2
        } while ([DateTimeOffset]::Now -lt $deadline)
        $healthy = Test-PackageHealthy -Package $finalPackage
    }

    if ($DiagnoseOnly) {
        $diagnosticPurchasePackage = Get-AppxPackage -Name $script:StorePurchasePackageName -ErrorAction SilentlyContinue | Select-Object -First 1
        $purchaseHealthy = Test-StorePurchasePackageHealthy -Package $diagnosticPurchasePackage
        if ($healthy) {
            Write-RepairLog -Level OK -Message "Store установлен и пакет здоров: $($finalPackage.PackageFullName)."
        }
        else {
            Add-Warning 'Store отсутствует или пакет поврежден.'
        }
        if (-not $purchaseHealthy) {
            Add-Warning 'Microsoft.StorePurchaseApp отсутствует или поврежден.'
        }
        $exitCode = if ($healthy -and $purchaseHealthy -and $script:Errors.Count -eq 0) { 0 } else { 2 }
    }
    else {
        if (-not $healthy) {
            throw 'После ремонта пакет Microsoft Store отсутствует или не прошел проверку.'
        }
        $purchasePackage = Get-AppxPackage -Name $script:StorePurchasePackageName -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not (Test-StorePurchasePackageHealthy -Package $purchasePackage)) {
            Install-StoreProduct -ProductId $script:StorePurchaseProductId -DisplayName 'Microsoft Store Purchase App'
            $purchasePackage = Get-AppxPackage -Name $script:StorePurchasePackageName -ErrorAction SilentlyContinue | Select-Object -First 1
            if (-not (Test-StorePurchasePackageHealthy -Package $purchasePackage)) {
                throw 'Microsoft Store установлен, но Microsoft.StorePurchaseApp отсутствует или поврежден.'
            }
        }
        if ($ResetCache) {
            Reset-StoreCache
        }
        if (-not $SkipLaunchCheck) {
            $launchVerified = Test-StoreLaunch
            if (-not $launchVerified) {
                throw 'Пакет Store установлен, но проверка запуска WinStore.App не пройдена.'
            }
        }
        else {
            $script:LaunchCheckSkipped = $true
        }
        Write-RepairLog -Level OK -Message "Microsoft Store исправен: $($finalPackage.PackageFullName)."
        $exitCode = if ($script:RebootRequired) { 3010 } else { 0 }
    }
}
catch {
    Add-RepairError $_.Exception.Message
    $finalPackage = Get-StorePackage
    $exitCode = if ($script:RebootRequired) { 3010 } else { 1 }
}
finally {
    $success = $exitCode -eq 0 -or ($exitCode -eq 3010 -and $null -ne $finalPackage -and $script:Errors.Count -eq 0)
    Write-FinalResult -Success $success -Package $finalPackage -LaunchVerified $launchVerified
    Write-RepairLog -Level INFO -Message "ExitCode=$exitCode; RebootRequired=$script:RebootRequired."
}

exit $exitCode
