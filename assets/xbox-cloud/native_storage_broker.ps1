# Request broker. Runs under Windows PowerShell 5.1 inside the Xbox app's package identity.
# Tokens and signatures stay in this process: they are never sent over the pipe, logged or saved.
#
# Pipe frames, both directions (integers are little-endian):
#   uint32 length of what follows | uint32 header length | header (UTF-8 JSON) | body (raw bytes)
# The broker first sends "ready" or "error", then answers each request with "response" or "error".
# Error messages carry only a code, a stage name and an HRESULT.
param(
    [Parameter(Mandatory = $true)][string]$PipeName,
    [Parameter(Mandatory = $true)][string]$Scid
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$script:MaxFrame = 96MB
$script:Stage = 'start'
$script:Client = $null

# ---- pipe framing ----

function Read-Exact([System.IO.Stream]$Stream, [int]$Count) {
    $buffer = New-Object byte[] $Count
    $offset = 0
    while ($offset -lt $Count) {
        $read = $Stream.Read($buffer, $offset, $Count - $offset)
        if ($read -le 0) { throw (New-Object System.IO.EndOfStreamException) }
        $offset += $read
    }
    return , $buffer
}

function Read-Frame([System.IO.Stream]$Stream) {
    $length = [BitConverter]::ToUInt32((Read-Exact $Stream 4), 0)
    if ($length -lt 4 -or $length -gt $script:MaxFrame) { throw (New-Object System.IO.InvalidDataException) }
    $headerLength = [BitConverter]::ToUInt32((Read-Exact $Stream 4), 0)
    if ($headerLength -gt ($length - 4) -or $headerLength -gt 1MB) { throw (New-Object System.IO.InvalidDataException) }
    $header = Read-Exact $Stream ([int]$headerLength)
    $body = Read-Exact $Stream ([int]($length - 4 - $headerLength))
    return @{
        Header = [System.Text.Encoding]::UTF8.GetString($header) | ConvertFrom-Json
        Body   = $body
    }
}

function Write-Frame([System.IO.Stream]$Stream, $Header, [byte[]]$Body) {
    if ($null -eq $Body) { $Body = New-Object byte[] 0 }
    $json = [System.Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -InputObject $Header -Compress -Depth 4))
    $length = 4 + $json.Length + $Body.Length
    if ($length -gt $script:MaxFrame) { throw (New-Object System.IO.InvalidDataException) }
    $Stream.Write([BitConverter]::GetBytes([uint32]$length), 0, 4)
    $Stream.Write([BitConverter]::GetBytes([uint32]$json.Length), 0, 4)
    $Stream.Write($json, 0, $json.Length)
    if ($Body.Length -gt 0) { $Stream.Write($Body, 0, $Body.Length) }
    $Stream.Flush()
}

function New-ErrorHeader([string]$Code, [string]$Stage, $Exception) {
    $hresult = ''
    if ($null -ne $Exception) {
        $hresult = '0x{0:X8}' -f $Exception.GetBaseException().HResult
    }
    return @{ type = 'error'; code = $Code; stage = $Stage; hresult = $hresult }
}

# ---- request policy ----

function Get-ErrorCode($Exception) {
    $cause = $Exception.GetBaseException()
    if ($cause -is [System.TimeoutException] -or $cause -is [System.OperationCanceledException]) { return 'timeout' }
    return 'other'
}

function Test-Scid([string]$Value) {
    if ($Value -notmatch '\A[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\z') { return $false }
    return $Value -eq '00000000-0000-0000-0000-000000000000' -or $Value -match '7952987a\z'
}

# Decides on the URL text itself, so nothing is normalised before it is judged.
function Test-AllowedUrl([string]$Method, [string]$Url, [string]$Xuid, [string]$ServiceId) {
    if (@('GET', 'POST', 'PUT', 'DELETE') -cnotcontains $Method) { return $false }
    # Printable ASCII only (no whitespace or controls), no backslash, no fragment.
    if ($Url -cnotmatch '\A[\x21-\x7E]+\z' -or $Url.Contains('\') -or $Url.Contains('#')) { return $false }

    $path = $Url.Split('?')[0]
    # Encoded dot, slash, backslash or NUL in the path.
    if ($path -match '%(2e|2f|5c|00)') { return $false }
    foreach ($segment in $path.Split('/')) {
        if ($segment -eq '.' -or $segment -eq '..') { return $false }
    }

    # Each prefix includes the scheme, exact host and first slash, which excludes userinfo and ports.
    $ordinal = [System.StringComparison]::Ordinal
    $titles = "https://titlehub.xboxlive.com/users/xuid($Xuid)/titles/"
    if ($Url.StartsWith($titles + 'titlehistory/', $ordinal) -or $Url.StartsWith($titles + 'titleid(2035456122)/', $ordinal)) {
        return $Method -ceq 'GET'
    }

    if ($ServiceId -eq '00000000-0000-0000-0000-000000000000') { return $false }
    $storage = "https://titlestorage.xboxlive.com/connectedstorage/users/xuid($Xuid)/scids/$ServiceId"
    if ($Method -ceq 'DELETE') { return $Url.StartsWith($storage + '/lock?', $ordinal) }
    return [string]::Equals($Url, $storage, $ordinal) -or
        $Url.StartsWith($storage + '/', $ordinal) -or
        $Url.StartsWith($storage + '?', $ordinal)
}

function Test-AllowedHeader([string]$Name, [string]$Value) {
    if ($Name -cnotmatch '\A[!#$%&''*+\-.^_`|~0-9A-Za-z]+\z') { return $false }
    if ($Value -match '[\x00-\x08\x0A-\x1F\x7F]') { return $false }
    # -notcontains ignores case. The last four could change who or what the request is.
    return @('authorization', 'signature', 'host', 'cookie', 'content-length',
        'proxy-authorization', 'transfer-encoding', 'x-http-method-override', 'x-http-method') -notcontains $Name
}

# ---- HTTP ----

function Reset-HttpClient {
    # Disposing the handler also closes its pooled connections.
    if ($null -ne $script:Client) { $script:Client.Dispose() }
    $script:Client = $null
}

function Get-HttpClient {
    if ($null -eq $script:Client) {
        $handler = New-Object System.Net.Http.HttpClientHandler
        $handler.AllowAutoRedirect = $false
        $handler.UseCookies = $false
        $handler.UseProxy = $false
        $client = New-Object System.Net.Http.HttpClient -ArgumentList $handler
        $client.Timeout = [TimeSpan]::FromSeconds(30)
        $client.MaxResponseContentBufferSize = $script:MaxFrame - 64KB
        $script:Client = $client
    }
    return $script:Client
}

# ---- WinRT sign-in ----

# Waits for an IAsyncOperation<T>. T comes from the declaring method's signature.
function Wait-WinRt($Operation, [type]$ResultType) {
    $task = $script:AsTask.MakeGenericMethod($ResultType).Invoke($null, @($Operation))
    if (-not $task.Wait(45000)) { throw (New-Object System.TimeoutException) }
    return $task.Result
}

function Initialize-WinRt {
    $script:Stage = 'load-types'
    Add-Type -AssemblyName System.Net.Http
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    [System.Net.ServicePointManager]::SecurityProtocol =
        [System.Net.ServicePointManager]::SecurityProtocol -bor [System.Net.SecurityProtocolType]::Tls12
    [System.Net.ServicePointManager]::Expect100Continue = $false

    $script:AsTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
        $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and
        $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
    } | Select-Object -First 1

    $script:ArgsType = [Microsoft.GamePlatform.Services.Identity.XboxAuthInitializationArgs, Microsoft.GamePlatform.Services, ContentType = WindowsRuntime]
    $script:ManagerType = [Microsoft.GamePlatform.Services.Identity.XboxAuthManager, Microsoft.GamePlatform.Services, ContentType = WindowsRuntime]
    $script:RequestType = [Microsoft.GamePlatform.Services.Identity.TokenRequest, Microsoft.GamePlatform.Services, ContentType = WindowsRuntime]
}

# Returns $false when the Xbox app has no user to sign in silently.
function Connect-XboxUser {
    $script:Stage = 'sign-in'
    $initArgs = $script:ArgsType::new('000000004424da1f', [uint32]704208617)
    $manager = $script:ManagerType::new($initArgs)
    $method = $script:ManagerType.GetMethod('TryAddDefaultUserSilentlyAsync', [type]::EmptyTypes)
    $script:UserType = $method.ReturnType.GetGenericArguments()[0]
    $script:User = Wait-WinRt ($manager.TryAddDefaultUserSilentlyAsync()) $script:UserType
    if ($null -eq $script:User) { return $false }
    $script:Xuid = [string]$script:User.XuidStr
    return $script:Xuid -match '\A[0-9]{1,20}\z'
}

# Signs and sends one request. Callers have already applied the request policy.
function Invoke-SignedRequest([string]$Method, [uri]$Uri, $Headers, [byte[]]$Body, [bool]$Refresh) {
    $script:Stage = 'token'
    $request = $script:RequestType::new($Method, $Uri.AbsoluteUri)
    $request.IgnoreTitleIdentity = $true
    if ($Refresh -and $request.PSObject.Properties['ForceRefresh']) { $request.ForceRefresh = $true }
    if ($Body.Length -gt 0) {
        $request.Body = [System.Runtime.InteropServices.WindowsRuntime.WindowsRuntimeBufferExtensions]::AsBuffer($Body)
    }
    $getToken = $script:UserType.GetMethod('GetTokenAndSignatureAsync', [type[]]@($script:RequestType))
    $auth = Wait-WinRt ($script:User.GetTokenAndSignatureAsync($request)) $getToken.ReturnType.GetGenericArguments()[0]

    $script:Stage = 'request'
    $message = New-Object System.Net.Http.HttpRequestMessage -ArgumentList (New-Object System.Net.Http.HttpMethod -ArgumentList $Method), $Uri
    $response = $null
    try {
        if ($Body.Length -gt 0 -or $Method -ceq 'POST' -or $Method -ceq 'PUT') {
            $message.Content = New-Object System.Net.Http.ByteArrayContent -ArgumentList (, $Body)
        }
        foreach ($pair in $Headers) {
            $name = [string]$pair[0]
            $value = [string]$pair[1]
            # Content-* headers are refused by the request collection and belong on the content.
            if (-not $message.Headers.TryAddWithoutValidation($name, $value)) {
                # .NET Framework refuses any content on a GET, so content headers are dropped there.
                if ($Method -ceq 'GET') { continue }
                if ($null -eq $message.Content) {
                    $message.Content = New-Object System.Net.Http.ByteArrayContent -ArgumentList (, $Body)
                }
                [void]$message.Content.Headers.TryAddWithoutValidation($name, $value)
            }
        }
        [void]$message.Headers.TryAddWithoutValidation('Authorization', [string]$auth.Token)
        if ($auth.Signature) {
            [void]$message.Headers.TryAddWithoutValidation('Signature', [string]$auth.Signature)
        }

        $script:Stage = 'http'
        try {
            $response = (Get-HttpClient).SendAsync($message).GetAwaiter().GetResult()
            $bytes = New-Object byte[] 0
            if ($null -ne $response.Content) {
                $bytes = $response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult()
            }
        }
        catch {
            Reset-HttpClient
            throw
        }

        $kept = @{}
        foreach ($name in @('etag', 'x-xbl-lock-ext', 'retry-after', 'x-err', 'x-ms-error-code', 'date', 'ms-cv', 'content-type')) {
            foreach ($collection in @($response.Headers, $response.Content.Headers)) {
                if ($null -eq $collection) { continue }
                $values = $null
                # TryGetValues throws for a name that belongs to the other collection.
                try { if ($collection.TryGetValues($name, [ref]$values)) { $kept[$name] = @($values) -join ', ' } }
                catch { continue }
            }
        }
        return @{ Status = [int]$response.StatusCode; Headers = $kept; Body = $bytes }
    }
    finally {
        if ($null -ne $response) { $response.Dispose() }
        $message.Dispose()
    }
}

# Returns $null once Xbox Live accepts the sign-in for this XUID, otherwise an error header.
function Confirm-Account {
    $uri = [uri]'https://profile.xboxlive.com/users/me/profile/settings?settings=Gamertag'
    $headers = @(, @('x-xbl-contract-version', '2'))
    $refresh = $false
    for ($attempt = 1; $attempt -le 4; $attempt++) {
        try {
            $result = Invoke-SignedRequest 'GET' $uri $headers (New-Object byte[] 0) $refresh
        }
        catch {
            if ($attempt -eq 4) { throw }
            Start-Sleep -Seconds $attempt
            continue
        }
        if ($result.Status -eq 200) {
            $script:Stage = 'verify-account'
            $profileData = [System.Text.Encoding]::UTF8.GetString($result.Body) | ConvertFrom-Json
            if ([string]$profileData.profileUsers[0].id -ceq $script:Xuid) { return $null }
            return New-ErrorHeader 'rejected' 'verify-account' $null
        }
        if ($result.Status -eq 401 -or $result.Status -eq 403) {
            if ($attempt -ge 3) { return New-ErrorHeader 'rejected' 'verify-account' $null }
            $refresh = $true
        }
        elseif ($result.Status -ne 429 -and $result.Status -lt 500) {
            break
        }
        if ($attempt -lt 4) { Start-Sleep -Seconds $attempt }
    }
    return New-ErrorHeader 'other' ('verify-account (HTTP {0})' -f $result.Status) $null
}

# Handles one request frame and returns the reply header and body.
function Invoke-BrokerRequest($Frame) {
    try {
        $script:Stage = 'policy'
        $ask = $Frame.Header
        $method = [string]$ask.method
        $url = [string]$ask.url
        $allowed = Test-AllowedUrl $method $url $script:Xuid $Scid
        if ($allowed) {
            # Judge what will really be sent too, in case parsing rewrote the text.
            $uri = [uri]$url
            $allowed = Test-AllowedUrl $method $uri.AbsoluteUri $script:Xuid $Scid
        }
        foreach ($pair in $ask.headers) {
            if (-not (Test-AllowedHeader ([string]$pair[0]) ([string]$pair[1]))) { $allowed = $false }
        }
        if ($method -ceq 'GET' -and $Frame.Body.Length -gt 0) { $allowed = $false }
        if (-not $allowed) {
            return @{ Header = (New-ErrorHeader 'denied' 'policy' $null); Body = $null }
        }

        $result = Invoke-SignedRequest $method $uri $ask.headers $Frame.Body ([bool]$ask.refresh)
        return @{
            Header = @{ type = 'response'; status = $result.Status; headers = $result.Headers }
            Body   = $result.Body
        }
    }
    catch {
        return @{ Header = (New-ErrorHeader (Get-ErrorCode $_.Exception) $script:Stage $_.Exception); Body = $null }
    }
}

# ---- main ----

function Start-Broker {
    $pipe = New-Object System.IO.Pipes.NamedPipeClientStream -ArgumentList '.', $PipeName,
        ([System.IO.Pipes.PipeDirection]::InOut), ([System.IO.Pipes.PipeOptions]::None),
        ([System.Security.Principal.TokenImpersonationLevel]::Anonymous)
    try {
        # Gives up, and so exits, if the application is not there within a minute.
        $pipe.Connect(60000)

        try {
            if (-not (Test-Scid $Scid)) {
                $failure = New-ErrorHeader 'other' 'arguments' $null
            }
            else {
                Initialize-WinRt
                if (Connect-XboxUser) { $failure = Confirm-Account }
                else { $failure = New-ErrorHeader 'not_signed_in' 'sign-in' $null }
            }
        }
        catch {
            $failure = New-ErrorHeader (Get-ErrorCode $_.Exception) $script:Stage $_.Exception
        }
        if ($null -ne $failure) {
            Write-Frame $pipe $failure $null
            $pipe.WaitForPipeDrain()
            return
        }
        Write-Frame $pipe @{ type = 'ready'; xuid = $script:Xuid } $null

        # A closed pipe surfaces as an exception from Read-Frame or Write-Frame and ends the loop.
        while ($true) {
            $reply = Invoke-BrokerRequest (Read-Frame $pipe)
            Write-Frame $pipe $reply.Header $reply.Body
        }
    }
    finally {
        Reset-HttpClient
        $pipe.Dispose()
    }
}

try { Start-Broker }
catch { exit 1 } # Nothing is printed: error text could contain account details.
exit 0
