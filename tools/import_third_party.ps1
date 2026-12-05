# Copy the local-only agent and audio set from the asset import plan.
# Bytes land in assets/third-party, which git ignores. The TSV is committed.
$ErrorActionPreference = "Stop"

$repo = Split-Path -Parent $PSScriptRoot
$blender = "C:\Program Files\Blender Foundation\Blender 5.1\blender.exe"
$converter = Join-Path $PSScriptRoot "fbx_to_glb.py"
$sourceArt = "I:\game assets\3d fab library data cache\claude-ue5 project assets\SourceArt"
$storm = "I:\game assets\gamedevmarket assets\Sci Fi Sound Effects Bundle\Stormwave Audio Sci-Fi Sound Effects Bundle"
$sonniss = "I:\game assets\gdc 2026 soniss audio"

function Find-OneFile([string]$root, [string]$name) {
    $hits = @(Get-ChildItem -LiteralPath $root -Recurse -File -Filter $name -ErrorAction SilentlyContinue)
    if ($hits.Count -ne 1) {
        throw "expected 1 '$name' under '$root', found $($hits.Count)"
    }
    return $hits[0]
}

function Copy-Audio([string]$role, [string]$root, [string]$name, [string]$license) {
    $file = Find-OneFile $root $name
    $destRel = "assets/third-party/audio/$role/$name"
    $destFull = Join-Path $repo ($destRel -replace '/', '\')
    $parent = Split-Path -LiteralPath $destFull
    if (-not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    Copy-Item -LiteralPath $file.FullName -Destination $destFull
    return [pscustomobject]@{
        Role = $role
        Dest = $destRel
        Source = $file.FullName
        License = $license
        Bytes = $file.Length
    }
}

$rows = New-Object System.Collections.Generic.List[object]

$agentDir = Join-Path $repo "assets\third-party\agents\dystopia-soldier"
New-Item -ItemType Directory -Force -Path $agentDir | Out-Null
$agentSources = @(
    @{ Out = "dystopia-soldier.glb"; Src = Join-Path $sourceArt "dystopia_soldier02\SK_Dystopia_Soldier_02.fbx" },
    @{ Out = "idle.glb"; Src = Join-Path $sourceArt "dystopia_soldier02_src\Animations\Dystopia_Soldier_02@Idle_01.FBX" },
    @{ Out = "walk.glb"; Src = Join-Path $sourceArt "dystopia_soldier02_src\Animations\Dystopia_Soldier_02@02_Walk.FBX" },
    @{ Out = "shot.glb"; Src = Join-Path $sourceArt "dystopia_soldier02_src\Animations\Dystopia_Soldier_02@02_Shot.FBX" },
    @{ Out = "reload.glb"; Src = Join-Path $sourceArt "dystopia_soldier02_src\Animations\Dystopia_Soldier_02@02_Reload.FBX" },
    @{ Out = "hit.glb"; Src = Join-Path $sourceArt "dystopia_soldier02_src\Animations\Dystopia_Soldier_02@Get_Hit.FBX" },
    @{ Out = "dead.glb"; Src = Join-Path $sourceArt "dystopia_soldier02_src\Animations\Dystopia_Soldier_02@Dead_01.FBX" }
)
foreach ($item in $agentSources) {
    if (-not (Test-Path -LiteralPath $item.Src)) { throw "missing $($item.Src)" }
    $destFull = Join-Path $agentDir $item.Out
    Write-Output "convert $($item.Out)"
    & $blender --background --python $converter -- $item.Src $destFull
    if ($LASTEXITCODE -ne 0) { throw "blender failed on $($item.Src)" }
    if (-not (Test-Path -LiteralPath $destFull)) { throw "no output $destFull" }
    $rows.Add([pscustomobject]@{
        Role = "agent"
        Dest = "assets/third-party/agents/dystopia-soldier/$($item.Out)"
        Source = $item.Src
        License = "Fab pack, not redistributable"
        Bytes = (Get-Item -LiteralPath $destFull).Length
    })
}

$audio = @(
    @{ Role = "rain"; Root = $sonniss; Name = "RAINConc_Rain Medium Exterior Splatter City Traffic 6_The Noisery_City Rain.wav"; License = "Sonniss GDC 2026, not redistributable" },
    @{ Role = "ui"; Root = $sonniss; Name = "UIGlitch_Designed_Glitch_Corrupted_Data Error_The Noisery_Rich Glitch_06.wav"; License = "Sonniss GDC 2026, not redistributable" },
    @{ Role = "ui"; Root = $sonniss; Name = "UIGlitch_User interface_Glitch_High_Electronic_The Noisery_Rich Glitch_05.wav"; License = "Sonniss GDC 2026, not redistributable" },
    @{ Role = "impact"; Root = $sonniss; Name = "DSGNImpt_Metal Hit Thud Thump Low Ring Geofon 1_The Noisery_Moaning Metal.wav"; License = "Sonniss GDC 2026, not redistributable" },
    @{ Role = "ambience"; Root = "I:\game assets\mighty game music pack"; Name = "1 - Phat Phrog Studios - Science Fiction Ambience - 3 Minute.mp3"; License = "Phat Phrog Studios, not redistributable" },
    @{ Role = "music"; Root = "I:\game assets\gamedevmarket assets\Sci Fi Fantasy Music"; Name = "Action - Inferior Design LOOP.wav"; License = "GameDev Market, not redistributable" },
    @{ Role = "weapons"; Root = $storm; Name = "Sci-Fi Small Ballistic Weapon Shot 4.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "weapons"; Root = $storm; Name = "Sci-Fi Cyber Weapon Shot 1.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "weapons"; Root = $storm; Name = "Small Laser Weapon Shot 1.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "weapons"; Root = $storm; Name = "Sci-Fi Grenade Launcher Shot 1.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "weapons"; Root = $storm; Name = "Sci-Fi Weapon Magazine Insert 1.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "weapons"; Root = $storm; Name = "Sci-Fi Weapon No Ammo 1.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "footsteps"; Root = $storm; Name = "Warehouse Metal Floor Footstep 1.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "footsteps"; Root = $storm; Name = "Heavy Metal Platform Footstep 1.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "ui"; Root = $storm; Name = "Sci-Fi Interface Synthetic Button 1.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "ui"; Root = $storm; Name = "Sci-Fi Hi-Tech Interface Hover Sound 1.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "impact"; Root = $storm; Name = "Game Futuristic Impact Sound 17.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "impact"; Root = $storm; Name = "Game Futuristic Impact Sound 11.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "doors"; Root = $storm; Name = "Game Futuristic Door Sound 1.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "ambience"; Root = $storm; Name = "Dark Sci-Fi Background Loop 1.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "ambience"; Root = $storm; Name = "Sci-Fi Dark Industrial Background Ambience Loop 2.wav"; License = "Stormwave, not redistributable" },
    @{ Role = "vehicles"; Root = $storm; Name = "Sci-Fi Spaceship Interface Mechanical Switch 2.wav"; License = "Stormwave, not redistributable" }
)
foreach ($item in $audio) {
    $rows.Add((Copy-Audio $item.Role $item.Root $item.Name $item.License))
}

$tsv = New-Object System.Collections.Generic.List[string]
$tsv.Add("role`tdest`tsource`tlicense`tcommitted")
foreach ($row in $rows) {
    $tsv.Add("$($row.Role)`t$($row.Dest)`t$($row.Source)`t$($row.License)`tno")
}
$utf8 = New-Object System.Text.UTF8Encoding $false
$tsvPath = Join-Path $repo "assets\data\imports\third-party.tsv"
[System.IO.File]::WriteAllLines($tsvPath, $tsv, $utf8)

$md = New-Object System.Collections.Generic.List[string]
$md.Add("# Third-party local imports")
$md.Add("")
$md.Add("Imported on 2026-12-05 by ``tools/import_third_party.ps1``. These files are on disk under ``assets/third-party/`` and are gitignored. The public repository records the paths only.")
$md.Add("")
$md.Add("| Role | Destination | Bytes | License |")
$md.Add("| --- | --- | ---: | --- |")
foreach ($row in $rows) {
    $md.Add("| $($row.Role) | ``$($row.Dest)`` | $($row.Bytes) | $($row.License) |")
}
$md.Add("")
$md.Add("Source paths are the ``source`` column of ``assets/data/imports/third-party.tsv``.")
New-Item -ItemType Directory -Force -Path (Join-Path $repo "docs\imports") | Out-Null
[System.IO.File]::WriteAllLines((Join-Path $repo "docs\imports\third-party.md"), $md, $utf8)

"imported $($rows.Count) files"
