# The MSFS add-on's catalogue (IDEAS.md "The add-on's catalogue", points 1, 9, 10 and 11): every
# simulation variable SideStick can read, by its SimConnect name, with its unit and the SDK's category, and every event
# it can send (the commands), by its name and category, read from the SDK's documentation pages
# and written to catalogue.toml. Run by hand once per sim update:
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\catalogue.ps1
#
# Only facts are kept: the name, the unit SimConnect takes, the category (the page's title), whether it's settable and
# where its page is (for the field's ⓘ). **No word of Microsoft's descriptions** (point 2: the SDK's licence gives no
# right to reuse them): an enum's values, a unit's notes ("0 = off 32K = full") are dropped. A variable that isn't a
# number (a string, a structure) is left out: SideStick reads numbers. A unit the table below doesn't know stops the
# script: add it to the table (checked against the SDK's own units page) and run it again.
#
# The pages: MSFS 2020's (2024's to add once their addresses are known: "The catalogue's review", point 3). Nothing is read at
# run time, nothing of Microsoft's is saved in the repo but the facts in the result.
# -Cache <folder>: keep the pages there and read them from there next time (while working on the table; outside the
# repo: they are Microsoft's).
param([string] $Cache)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$out = Join-Path $root 'catalogue.toml'
$docs = 'https://docs.flightsimulator.com/html/Programming_Tools/SimVars/'
$eventDocs = 'https://docs.flightsimulator.com/html/Programming_Tools/Event_IDs/'
# The pages of events (the commands), in the index's order.
$eventPages = @(
    'Aircraft_Autopilot_Flight_Assist_Events.htm',
    'Aircraft_Electrical_Events.htm',
    'Aircraft_Engine_Events.htm',
    'Aircraft_Flight_Control_Events.htm',
    'Aircraft_Fuel_System_Events.htm',
    'Aircraft_Instrumentation_Events.htm',
    'Aircraft_Misc_Events.htm',
    'Aircraft_Radio_Navigation_Events.htm',
    'Helicopter_Specific_Events.htm',
    'Miscellaneous_Events.htm',
    'View_Camera_Events.htm'
)

# The pages of variables, in the index's order. "Simulation Variable Units" is read for the unit names only.
$pages = @(
    'Aircraft_SimVars/Aircraft_AutopilotAssistant_Variables.htm',
    'Aircraft_SimVars/Aircraft_Brake_Landing_Gear_Variables.htm',
    'Aircraft_SimVars/Aircraft_Control_Variables.htm',
    'Aircraft_SimVars/Aircraft_Electrics_Variables.htm',
    'Aircraft_SimVars/Aircraft_Engine_Variables.htm',
    'Aircraft_SimVars/Aircraft_FlightModel_Variables.htm',
    'Aircraft_SimVars/Aircraft_Fuel_Variables.htm',
    'Aircraft_SimVars/Aircraft_Misc_Variables.htm',
    'Aircraft_SimVars/Aircraft_RadioNavigation_Variables.htm',
    'Aircraft_SimVars/Aircraft_System_Variables.htm',
    'Camera_Variables.htm',
    'Helicopter_Variables.htm',
    'Miscellaneous_Variables.htm',
    'Services_Variables.htm'
)

function Get-Page([string] $page, [string] $base = $docs) {
    if ($Cache) {
        $file = Join-Path $Cache (($base -replace '.*/([^/]+)/$', '$1_') + $page -replace '[/\\]', '_')
        if (Test-Path $file) { return [System.IO.File]::ReadAllText($file, [System.Text.Encoding]::UTF8) }
    }
    $r = Invoke-WebRequest -UseBasicParsing -Uri ($base + $page)
    # The pages are UTF-8; PowerShell 5.1 guesses Latin-1 without a charset header.
    $text = [System.Text.Encoding]::UTF8.GetString($r.RawContentStream.ToArray())
    if ($Cache) {
        New-Item -ItemType Directory -Force $Cache | Out-Null
        [System.IO.File]::WriteAllText($file, $text, [System.Text.Encoding]::UTF8)
    }
    $text
}

function Get-Text([string] $html) {
    $t = [regex]::Replace($html, '<(br|/?p|/?div|/?li)\b[^>]*>', ' ')
    $t = [regex]::Replace($t, '<[^>]+>', '')
    $t = [System.Net.WebUtility]::HtmlDecode($t)
    ([regex]::Replace($t, '\s+', ' ')).Trim()
}

# The units SimConnect takes: the first column of the SDK's units page, each spelling it lists ("knot, knots").
$known = @{}
$unitsPage = Get-Page 'Simulation_Variable_Units.htm'
foreach ($row in [regex]::Matches($unitsPage, '<tr[^>]*>\s*<td[^>]*>(.*?)</td>', 'Singleline')) {
    foreach ($u in (Get-Text $row.Groups[1].Value).Split(',')) {
        $u = $u.Trim().ToLowerInvariant()
        if ($u) { $known[$u] = $true }
    }
}

# The docs' unit (its Units column, notes and all) to the unit SimConnect takes; $null: not a number, left out. Each
# result is checked against the units page. The first match wins.
$table = @(
    @('^(string|struct|simconnect_|pid_struct|returns a struct|-$|$)', $null),
    @('^(bool|boolean)\b', 'bool'),
    @('^percent over 100', 'percent over 100'),
    @('^(percent|percentage)\b', 'percent'),
    @('^position \(-16k to 0\)', 'position 16k'),
    @('^position 16k', 'position 16k'),
    @('^position \(0 to 32k\)', 'position 32k'),
    @('^position \(0 to 16k\)', 'position 16k'),
    @('^on get: percent over 100', 'percent over 100'),
    @('^(integer|per second)$', 'number'),
    @('^mask\b', 'mask'),
    @('^flags\b', 'flags'),
    @('^bcd16$', 'frequency bcd16'),
    @('^degrees\.$', 'degrees'),
    @('^foot pounds \(ftlbs\) per second', 'ft lb per second'),
    @('^foot pounds$', 'foot pound'),
    @('^feet (\(ft\)? ?)?(/|per )minute', 'feet/minute'),
    @('^meters per second$', 'meters/second'),
    @('^position 128', 'position 128'),
    @('^position$', 'position'),
    @('^rpm \(0 to 16384', 'rpm 1 over 16k'),
    @('^ratio \(0-16384\)', 'ratio'),
    @('^enum\b', 'enum'),
    @('^feet (\(ft\)? ?)?per second squared', 'feet per second squared'),
    @('^feet (\(ft\)? ?)?per second', 'feet/second'),
    @('^feet \(ft\)$', 'feet'),
    @('^ft$', 'feet'),
    @('^pounds \(lbs\)', 'pounds'),
    @('^kias$', 'knots'),
    @('^(pounds per square inch|pound-force per square inch)', 'psi'),
    @('^(pounds per square foot|pound force per square foot|psf)', 'psf'),
    @('^inches of mercury', 'inches of mercury'),
    @('^kilo pascal', 'kilopascal'),
    @('^square feet', 'square feet'),
    @('^slugs per feet squared', 'slug feet squared'),
    @('^.+$', '')   # anything else: as written, if the units page knows it
)

function Get-Unit([string] $docsUnit, [string] $name) {
    $u = $docsUnit.ToLowerInvariant()
    foreach ($t in $table) {
        if ($u -match $t[0]) {
            if ($null -eq $t[1]) { return $null }
            $unit = if ($t[1] -eq '') { $u } else { $t[1] }
            if (-not $known.ContainsKey($unit)) {
                $script:unknown += "  ${name}: `"$docsUnit`" -> `"$unit`""
                return $null
            }
            return $unit
        }
    }
}

$lines = New-Object System.Collections.Generic.List[string]
$lines.Add('# Generated by tools\catalogue.ps1 from the MSFS SDK''s documentation: do not edit by hand, run the script.')
$lines.Add('# Facts only (IDEAS.md "The add-on''s catalogue"): each variable''s SimConnect name, the unit SimConnect takes, the')
$lines.Add('# SDK''s category and whether the sim lets it be set; each command''s (an event: "out" only) by its name and category.')
$lines.Add('# No description: Microsoft''s are linked, never copied.')
$lines.Add('format = 1')
$lines.Add('# The sims every entry is for, unless it says otherwise.')
$lines.Add('sims = ["2020"]')
$lines.Add("# Where a category's page is: docs + its page, and + ""#"" + an entry's name for the entry's own row.")
$lines.Add("docs = ""$docs""")
$lines.Add("# The commands' pages (their categories, [[command_category]], after the variables').")
$lines.Add("command_docs = ""$eventDocs""")

$unknown = @()
$count = 0
$settables = 0
$left = 0
$seen = @{}
foreach ($page in $pages) {
    $html = Get-Page $page
    $title = Get-Text ([regex]::Match($html, '<title>([^<]*)</title>').Groups[1].Value)
    if (-not $title) { $title = Get-Text ([regex]::Match($html, '<h1[^>]*>(.*?)</h1>', 'Singleline').Groups[1].Value) }
    # "Aircraft Brake/Landing Gear Variables" to "Brake/Landing Gear"; the aircraft's "Misc." kept apart from the
    # sim's "Miscellaneous".
    $category = $title -replace " Variables$", ""
    if ($category -ne "Aircraft Misc.") { $category = $category -replace "^Aircraft ", "" }
    $lines.Add('')
    $lines.Add('[[category]]')
    $lines.Add("name = ""$category""")
    $lines.Add("page = ""$page""")
    $lines.Add('reads = [')
    $rows = [regex]::Matches($html, '<tr[^>]*>\s*<td><a id="[^"]+"></a>(.*?)</tr>', 'Singleline')
    # A page whose rows don't match (the docs' markup changed) would write an empty category without a word: stop.
    if ($rows.Count -eq 0) {
        Write-Host "catalogue: no rows read on $page (has the docs' markup changed?), nothing written" -ForegroundColor Red
        exit 1
    }
    foreach ($row in $rows) {
        $cells = [regex]::Matches($row.Groups[1].Value, '<td[^>]*>(.*?)</td>', 'Singleline')
        # The row's first cell is the name; then the description (never read), the unit, settable.
        $first = [regex]::Match($row.Groups[1].Value, '^(.*?)</td>', 'Singleline').Groups[1].Value
        $name = Get-Text $first
        $docsUnit = if ($cells.Count -ge 2) { Get-Text $cells[1].Value } else { '' }
        $settableCell = if ($cells.Count -ge 3) { $cells[2].Value } else { '' }
        # Two numbers ("SLING ACTIVE PAYLOAD STATION:index, param"): the form asks for one, left out.
        if ($name -match ':index,') { $left++; continue }
        $numbered = $name -match ':index$'
        $name = ($name -replace ':index$', '').Trim()
        if ($name -notmatch '^[A-Z0-9][A-Z0-9 _]*$') {
            Write-Host "catalogue: a name not as expected on $page`: `"$name`"" -ForegroundColor Red
            exit 1
        }
        $unit = Get-Unit $docsUnit $name
        if ($null -eq $unit) { $left++; continue }
        if ($seen.ContainsKey($name)) { continue }   # listed on two pages: its first
        $seen[$name] = $true
        $settable = $settableCell -match 'checkmark_kick'
        $entry = "  { name = ""$name"", unit = ""$unit"""
        if ($numbered) { $entry += ', numbered = true' }
        if ($settable) { $settables++ }
        if ($settable) { $entry += ', settable = true' }
        $lines.Add($entry + ' },')
        $count++
    }
    $lines.Add(']')
}

if ($unknown.Count) {
    Write-Host "catalogue: units not on the SDK's units page, add them to the table (nothing written):" -ForegroundColor Red
    $unknown | ForEach-Object { Write-Host $_ }
    exit 1
}
# The whole far below the 2020 SDK's 1,191, or nothing settable (a renamed checkmark class): the markup changed, stop.
if ($count -lt 1000) {
    Write-Host "catalogue: only $count variables read (the 2020 SDK has about 1,191): has the docs' markup changed? Nothing written" -ForegroundColor Red
    exit 1
}
if ($settables -eq 0) {
    Write-Host "catalogue: no variable read as settable (its checkmark no longer found?), nothing written" -ForegroundColor Red
    exit 1
}

# The commands (points 9 and 10, "out" entries): every event the sim takes, by its SimConnect name, from the SDK's event
# pages, after the variables in a [[command_category]] of their own (so a build that knows only the reads passes over
# them). A name only, and `value = true` for one that takes a value (its name says so: below). The docs' parameters and
# descriptions are Microsoft's words (point 2), never kept. Events
# the docs mark unused are left out: a name followed by the `deprecated` mark, a table under the page's "deprecated"
# heading, a row whose description starts "Not (currently) used in the simulation", "No longer used" or "Deprecated" (read
# for that only, never kept). Only at its start: the docs stick "Not currently used" on real ones too (the condition levers).
# The fuel selector's codes table holds values, not events: only tables headed by the event's name are read.
$sendCount = 0
$twice = 0
$values = 0
# Named like a value (`_SET`) but a plain command: each sets one position, no number (the docs).
$setCommands = @('AUTOBRAKE_HI_SET', 'AUTOBRAKE_LO_SET', 'AUTOBRAKE_MED_SET')
$ranges = 0
$dropped = 0
$sendSeen = @{}
foreach ($page in $eventPages) {
    $html = Get-Page $page $eventDocs
    $title = Get-Text ([regex]::Match($html, '<title>([^<]*)</title>').Groups[1].Value)
    $category = $title -replace " Events$", ""
    if ($category -ne "Aircraft Misc.") { $category = $category -replace "^Aircraft ", "" }
    $lines.Add('')
    $lines.Add('[[command_category]]')
    $lines.Add("name = ""$category""")
    $lines.Add("page = ""$page""")
    $lines.Add('sends = [')
    $onPage = 0
    $before = 0
    $script:deprecatedSection = $false
    foreach ($table in [regex]::Matches($html, '<table\b.*?</table>', 'Singleline')) {
        # The headings before this table, since the last one: a "deprecated" section drops it whole.
        $lead = $html.Substring($before, $table.Index - $before)
        $before = $table.Index + $table.Length
        $heading = [regex]::Matches($lead, '<h[1-6]\b[^>]*>', 'Singleline')
        if ($heading.Count -and $heading[$heading.Count - 1].Value -match 'id="deprecated"') { $script:deprecatedSection = $true }
        elseif ($heading.Count) { $script:deprecatedSection = $false }
        $heads = @([regex]::Matches($table.Value, '<th[^>]*>(.*?)</th>', 'Singleline') | ForEach-Object { Get-Text $_.Groups[1].Value })
        if ($heads.Count -eq 0 -or $heads[0] -notin @('Event Name', 'Key', 'String Name')) { continue }
        $describe = [array]::IndexOf($heads, 'Description')
        foreach ($row in [regex]::Matches($table.Value, '<tr[^>]*>(.*?)</tr>', 'Singleline')) {
            $cells = [regex]::Matches($row.Groups[1].Value, '<td[^>]*>(.*?)</td>', 'Singleline')
            if ($cells.Count -eq 0) { continue }   # the header row
            $names = [regex]::Matches($cells[0].Groups[1].Value, '<code[^>]*>(.*?)</code>(\s*<span class="deprecated">)?')
            if ($names.Count -eq 0) {
                Write-Host "catalogue: a row with no event name on $page (has the docs' markup changed?), nothing written" -ForegroundColor Red
                exit 1
            }
            $unused = $script:deprecatedSection
            if (-not $unused -and $describe -ge 0 -and $describe -lt $cells.Count) {
                $unused = (Get-Text $cells[$describe].Groups[1].Value) -match '^(Not (currently )?used (in|by) the sim|No longer used|Deprecated\b)'
            }
            foreach ($n in $names) {
                $name = Get-Text $n.Groups[1].Value
                if ($unused -or $n.Groups[2].Success) { $dropped++; continue }
                # A range written short ("DEBUG_A - Z", the debug keys): not a name, left out.
                if ($name -match '^[A-Z0-9_]+ - [A-Z0-9]+$') { $ranges++; continue }
                if ($name -notmatch '^[A-Z0-9][A-Z0-9_]*$') {
                    Write-Host "catalogue: an event name not as expected on $page`: `"$name`"" -ForegroundColor Red
                    exit 1
                }
                # Listed on two pages (the steering on the aircraft's and the helicopter's): its first, as a variable's.
                if ($sendSeen.ContainsKey($name)) { $twice++; continue }
                $sendSeen[$name] = $page
                # A value, never a button's command: by its name, the
                # docs' parameter column being unreliable both ways (AXIS_PROPELLER_SET says none, a breaker's toggle has words).
                $takesValue = $name -match '^AXIS_|_SET($|_|\d)' -and $name -notin $setCommands
                if ($takesValue) { $lines.Add("  { name = ""$name"", value = true },"); $values++ }
                else { $lines.Add("  { name = ""$name"" },") }
                $sendCount++
                $onPage++
            }
        }
    }
    if ($onPage -eq 0) {
        Write-Host "catalogue: no events read on $page (has the docs' markup changed?), nothing written" -ForegroundColor Red
        exit 1
    }
    $lines.Add(']')
}
# The 2020 SDK lists about 1,840 events in use: far fewer, the markup changed.
if ($sendCount -lt 1500) {
    Write-Host "catalogue: only $sendCount events read (the 2020 SDK has about 1,840): has the docs' markup changed? Nothing written" -ForegroundColor Red
    exit 1
}

[System.IO.File]::WriteAllLines($out, $lines, (New-Object System.Text.UTF8Encoding $false))
Write-Host "catalogue: $count variables ($left not numbers, left out) and $sendCount commands ($values taking a value; $dropped unused, left out; $twice on two pages, kept once; $ranges written as a range, left out) written to catalogue.toml"
