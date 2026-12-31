# InsightCraft

[Deutsch](README.md) · English · [Changelog in German](CHANGELOG.md) · [Test report in German](TESTBERICHT.md)

InsightCraft 1.7.1 is a local report designer for Windows. Build interactive reports from local files, link tables, and refresh calculations when new data arrives. The app runs offline without an account.

![InsightCraft in dark mode showing monthly revenue, costs, profit and regional sales](docs/dashboard-en.png)

You can open the separate German example report `InsightCraft-1.7.1-Beispiel-Vertrieb.icraft` from the release via **File → Open**. It uses synthetic data. Press **F1** for a built-in German practice report. The eight additional reports are available in a separate practice archive.

To try model exchange, extract `InsightCraft-1.7.1-Modell-PBIP.zip` completely. Choose **File → Power BI · Import/Export → Open embedded data from PBIP/PBIT …** and select `InsightCraft.pbip` inside that folder or the separate `InsightCraft-1.7.1-Modell.pbit`. The **Überblick** page should show €118,600 in revenue, €81,289 in costs and €37,311 in profit across all regions. The separate `InsightCraft-1.7.1-Beispiel-PBIP.zip` contains only results per visual.

## Install

For the **installation-free version**, extract `InsightCraft-1.7.1-Windows-x64.zip` completely and launch `InsightCraft.exe`. Preferences and recovery data still use your local Windows profile. This version registers no file associations or services.

Run the unsigned Windows x64 setup with an OpenGL-capable driver. Choose the current user or install for everyone with administrator rights. Preserve the existing scope during upgrades. For a separate local profile in a writable ZIP folder use `InsightCraft.exe --portable`.

Launch InsightCraft from the Start menu or select it under **Open with** in Windows Explorer for `.icraft` reports and `.ictemplate` templates. To switch from German to English, open the gear icon, choose **English** and save your settings. Press **Ctrl+K** to find any command by name.

## Fixes in 1.7.1

- Manual filters survive an axis change. Duplicated comparison cards keep their click-filter exceptions.
- Review existing measures that use `DISTINCTCOUNT` on columns with blanks. A blank now counts once. Filtering and sorting keep adjacent signed 64-bit integer keys distinct.
- CSV import handles spaces before quoted multiline fields. Invalid Excel sheet references and ODS formulas without a cached result are reported.
- New job templates use an absolute report path. HTML titles follow the selected slice. An unrelated export failure no longer disables scheduled refresh.

## New in 1.7.0

Open **File → Print studio** for vector PDF, SVG, PNG and static PowerPoint slides. **File → Open in Viewer** allows temporary filters. Use the separate Viewer shortcut or `InsightCraft.exe --viewer` for read-only navigation. The viewer does not restrict access to the underlying data.

Choose **File → Local jobs and diagnostics** to opt into automatic local refresh for a saved report. The optional JSON job runner accepts --job followed by your plan file. The editor keeps up to five protected previous saves when enabled. Use File to recover earlier versions or salvage intact tables. Press Ctrl+L for alignment, chart layers, scenario controls and interactive reports. Modeling supports inactive and bidirectional relationships, calendar and calculated tables. The M editor can retain script drafts and comments on request.

For more detail see the German [local guide](LOKAL17.md), [designer guide](DESIGN17.md), [data guide](DATEN17.md), [model guide](MODELL17.md) and [eight practice reports](PRAXIS17.md).

### Getting started

- **Import several files at once.** Select local files or drop a folder into the window to combine files with matching schemas.
- **Refresh selected sources.** With connections in place, **Refresh** opens the source selection. Choose the tables to update and check the file paths if multiple workbooks use the same sheet names.
- **Protect your changes.** If the open report file has changed on disk or was deleted, InsightCraft warns you when you save. Use **Save as** to keep your changes in a new file.
- **Work locally.** SQLite is the default database. Files and SQLite databases are processed on your computer. An ODBC connection that you configure may contact a server. This distribution includes neither the cloud adapter nor the team portal. **File → Save as HTML** creates a report that you can open in a local browser.

## Build a first report

Save these rows as `sales.csv` and drop the file onto InsightCraft.

```csv
Region,Revenue,Costs
North,120,80
South,100,75
North,50,40
```

1. Check the preview and choose **Load**. Under **New column**, name the column `Profit` and enter `[Revenue] - [Costs]`. Choose **Calculate column**. The first row should show **40**.
2. Return to **Report view**, add a column chart and select `Region` as its category. Under **Build → Dynamic measure**, enter `SUM([Revenue]) - SUM([Costs])`. This expression evaluates each group under the current filters. Save frequently used calculations as model measures. The chart should show **50** for North and **25** for South.
3. Save the report as an `.icraft` file. Change the first revenue value in the CSV from `120` to `130` and save the CSV. Under **Data & export → Refresh sources**, select the table and choose **Refresh selection**. The first row now shows **50** and North totals **60**.

**Query steps** lets you review, reorder or remove data transformations. Refresh replays the saved steps and formulas. It replaces manual row edits. After reopening a report, reconnect using **Connect file**, **Connect database** or a previously saved connection profile.

## Data and reporting

- Import CSV, TSV, TXT, JSON, JSONL, XML, ZIP, ODS and visible XLSX sheets. Recalculate and save Excel workbooks first so their cached formula values are current.
- Inspect relationship direction and unmatched keys in the model view. Use slicers, matrices, combo charts and coordinate maps across multiple report pages.
- Export selected columns or visual results to CSV or XLSX. Export the current page to PNG or PDF, or all pages to PDF. Page exports use raster images at window resolution.

Local text imports allow up to 1 GiB per file, JSON up to 256 MiB. Each imported table supports up to ten million rows, 512 columns and 40 million data cells. Multi-file imports allow up to 60 million cells. Serialized reports are limited to 2 GiB. Free RAM, calculations and format-specific limits can reduce the practical limit.

### Numbers, dates and text

- **Numbers.** The app recognizes values such as `1.234.567,89`, `1,234,567.89`, `1 200,50 €` and `($125.00)`. The last value means −125. A single dot or comma is a decimal separator, so `1,234` means 1.234. Enter one thousand two hundred and thirty-four as `1234` or set the culture explicitly in the M editor. Invalid groups such as `1 2 3` are rejected as numbers.
- **Dates.** Prefer `2026-04-03`. The app also recognizes `03.04.2026`, timestamps and unambiguous forms such as `12/31/2026`. For `03/04/2026`, set a culture such as `en-US` for March 4 or `en-GB` for April 3. Timestamps retain their stated calendar day.
- **JSON.** Each object in a flat array needs unique field names. The original numeric text survives import, including very long IDs and decimal values. Use text comparison for IDs. Calculations use floating-point numbers.
- **Excel.** Literal text such as `_x0041_` survives export and re-import. Date cells retain their original day near midnight. Time values can include milliseconds and elapsed times formatted as `[h]:mm:ss` can exceed 24 hours.

### Databases

**Database query** accepts a single read-only `SELECT` statement. Local SQLite uses the Windows SQLite library. For SQL Server, PostgreSQL, MySQL or another ODBC source, install a compatible 64-bit ODBC driver and use a DSN or driver connection string with a read-only account. The driver must confirm read-only access. Connection security and logging depend on the driver and server.

## Analysis sample and reporting features

Open `InsightCraft-1.7.1-Analyse.icraft` to edit the example or `InsightCraft-1.7.1-Analyse.html` to view it in a browser. Both use synthetic data.

![Targets, latest monthly sales, profit, a waterfall chart and stacked columns in the German sample](docs/analysis.png)

Click a linked category in the HTML report to change the selection on every page. Choose **Data** to see a sortable table. Large series, maps and unsupported values use a table. **More rows** loads the next 150 rows. Printing includes filtered table rows on the active page. If loading them would add more than 150,000 cells, the report displays a notice. Narrow the selection before printing.

### Compare targets and trends

**Visualizations → Build** offers five additional visual types.

| Visual | Use |
| --- | --- |
| Waterfall | Trace positive and negative contributions to a total. |
| Gauge | Set an optional fixed target for the measure. |
| KPI | Compare the last category with a target or the previous value. Categories follow source order or chronological order for grouped dates. |
| Stacked columns | Choose a legend field with up to 12 values from the values table. Positive and negative amounts stack separately. |
| 100% stacked columns | Compare shares within each category. This view requires nonnegative values. |

Click a segment to filter by category. Fixed targets remain static in model PBIP, PBIT and PBIX with data. Thin PBIX omits the target. Check measures, field mappings and layout in the receiving application.

### Ranking and data quality in the M editor

The eight new templates cover column profiles, ranking, top 10, alternate rows, leading blanks, column prefixes, quartiles and the most frequent value. The following query returns the two **rows** with the highest revenue in the example above. To rank regions, first group by region.

~~~powerquery
let
    TopN = 2,
    Ranked = Table.AddRankColumn(CurrentTable, "Rank", {"Revenue", Order.Descending},
        [RankKind = RankKind.Competition])
in
    Table.FirstN(Ranked, TopN)
~~~

For ties, `Competition` assigns 1, 1, 3, `Dense` assigns 1, 1, 2 and `Ordinal` assigns 1, 2, 3. Leading `let` constants can hold numbers, text, dates and simple lists. Values are inlined into the saved steps on load. Save the M draft separately to edit parameter definitions later.

- `Table.Profile` reports extremes and counts per column, plus mean and sample standard deviation for numeric columns. Blanks count as a distinct value. `List.Mode` and `List.Percentile` extend grouping. The latter accepts one percentile between 0 and 1.
- `Table.MinN` and `Table.MaxN` select rows by sort keys. `Table.FirstN`, `Table.LastN`, `Table.Skip` and `Table.RemoveLastN` accept an `each` condition and process consecutive rows until the first mismatch.
- `Table.RemoveRows` and `Table.AlternateRows` remove ranges or repeating rows. `Table.PrefixColumns` and `Table.TransformColumnNames` change headers. `Table.Buffer` operates on tables already in memory.

### Time and cash flows in DAX

**Model measures → Time and cash flows** includes six templates. For a fiscal year ending June 30, use `TOTALYTD(SUM([Revenue]), [Date], "6/30")` to calculate revenue since July 1. Supply a date column with a continuous range of days.

`CALENDAR`, `DATEVALUE` and literals such as `dt"2026-07-01"` work with whole dates. Time functions such as `DATESYTD` can return virtual tables for variables and iterators. Other additions include `KEEPFILTERS` with tables and `TREATAS`, `FIRSTNONBLANK`, `LASTNONBLANK`, their VALUE variants, `COUNTAX`, `GEOMEANX`, `CONTAINS` and `ISEMPTY`. Use `XIRR` and `XNPV` with irregularly dated cash flows. Local measures still return numbers or blanks.

### Local HTML reports

Under **File → Save as HTML**, combine two selectors and switch between supported SVG charts and results tables. Each selector supports up to 64 choices, with a combined limit of 512 combinations including **All**. The equivalent command below assumes an unprotected report with a `Sales` table and `Region` and `Product` columns.

~~~powershell
$App = Join-Path $env:ProgramFiles "InsightCraft\InsightCraft.exe"
& $App --export-web ".\Sales.icraft" ".\Results.html" --selector Sales Region --selector Sales Product --en | Out-Host
~~~

## PBIX and data connections

### Export a PBIX with data

Set up the [optional Python environment](bridge/README.md) with PBIXRay and `pbix-mcp` 0.9.154 from [requirements-export.txt](bridge/requirements-export.txt). Installation of these packages is separate. Once installed, the export runs offline.

1. Open a report and choose **File → Power BI · Import/Export**.
2. Enable **Model export with all rows** and **Run the selected local Python environment**.
3. Choose **Save PBIX with data …**, select your trusted `python.exe` and enter a new local file name.

This experimental export creates an embedded VertiPaq import model for supported tables, relationships and measures. Limits include 128 nonempty tables, 250,000 rows per table, four million cells overall and 64 MiB for the PBIX. The adapter may reject large tables below these limits. PBIXRay reads back the model and checks row values, measure expressions and relationships. **Every saved row is included in unencrypted form, even rows excluded by filters.** The export omits source connections, connection credentials and access policies. Check data types, formulas, labels and sensitive contents. The sales example was compared against 140 values from Power BI Desktop. Other models and layouts require individual validation.

During PBIX creation the adapter writes temporary SQLite metadata files with embedded values under Windows Temp. It removes them on normal exit. An interrupted export may leave files behind. Regular import of your own PBIX with data from 1.6 restores supported filters, bookmarks and formatting from the annotations if the saved layout hash matches the report. Third-party or modified files may omit these settings. Keep your original `.icraft` file. For exchanging your own models with these annotations you can also use model PBIP or PBIT.

Use **PBIX with data** to try the sample `InsightCraft-1.7.1-Modell.pbix` with the [import adapter](bridge/README.md). By default the importer uses visible fields. For reports you own and have permission to export, **Include hidden relationship keys** also reads keys of active, single-direction one-to-many relationships between visible tables. **These keys become visible in InsightCraft and may contain confidential data.** Review them before sharing.

The following commands use the installed application and the Python environment created in your Windows profile. Supply an unprotected input file, the full interpreter path and a new output file. Open password-protected reports in the application. The last command includes hidden relationship keys. Choose `--import-pbix` for standard import.

~~~powershell
$App = Join-Path $env:ProgramFiles "InsightCraft\InsightCraft.exe"
$Python = Join-Path $env:LOCALAPPDATA "InsightCraft\pbix-env\Scripts\python.exe"
& $App --export-pbix ".\Sales.icraft" ".\Sales.pbix" $Python | Out-Host
& $App --import-pbix-keys ".\Sales.pbix" ".\Sales-Import.icraft" $Python | Out-Host
~~~

### Restore your data connections

Under **Data & export → Refresh sources**, use **Save profile …** to create a new local `.icconnect` file. Profiles support files, SQLite, ODBC and pinned DirectQuery dashboards. Keep the profile private and separate from the report. It may contain paths, SQL, live filters and complete ODBC connection strings including passwords. Windows protects it with DPAPI for your account.

Reopen the matching report under the same Windows account. Choose **Load my profile and refresh …** under **Refresh sources**. The table and column names and order must match the profile. Confirm only a profile you created yourself. Loading replaces the connections and queries the sources immediately after confirmation. This can contact external servers. Simply opening the report never reads a profile or runs those queries.

### Calculations and transformations

- Rank selected regions with `RANKX(ALLSELECTED([Region]), SUM([Revenue]), , DESC, DENSE)`. The highest revenue gets rank 1 and ties share a rank. Use `TREATAS` within `CALCULATE` to apply values from disconnected tables and `IN` or `CONTAINSROW` for membership checks.
- Combine or compare tables with `UNION`, `EXCEPT`, `INTERSECT` and `DISTINCT`. Each grouping uses a single source. For a cross-table `UNION`, project compatible columns with `SELECTCOLUMNS`.
- New time capabilities include `PREVIOUSDAY`, `NEXTDAY`, `PARALLELPERIOD`, opening and closing balances, `NETWORKDAYS` with holidays and ISO week numbers with `WEEKNUM`. Wildcard matching and `CONCATENATEX` support intermediate text up to 1 MiB. The final measure returns a number or a blank.
- Use `Table.AggregateTableColumn` after a `LeftOuter` or `Inner` join with `Table.NestedJoin` for up to 32 summaries. `Table.Join` also supports right semi and right anti joins. Use `GroupKind.Local` for consecutive groups, with functions including `List.First`, `List.Last` and `List.StandardDeviation`.
- Transpose tables, promote or demote headers, or pivot data as shown below. Promoted headers and pivot column names persist in the query schema. Unexpected headers stop refresh.
- Parse local cell contents with `Json.Document` up to 256 KiB. Expand into scalar values using `Table.ExpandListColumn` and `Table.ExpandRecordColumn`. You can also expand lists from `Text.Split`.

~~~text
let
    S = CurrentTable,
    P = Table.Pivot(S, List.Distinct(S[Month]), "Month", "Revenue", List.Sum)
in
    P
~~~

## Power BI and modeling

### Choosing a Power BI export

Use **File → Power BI · Import/Export**. Keep the original `.icraft` report. Check totals, filters, data types and field bindings in the target application. Some visuals are simplified.

| Goal | Action | Output |
| --- | --- | --- |
| Share results | Leave model export off and choose **Choose project folder …** | A PBIP project with one results table per visual. Results can include individual values. |
| Continue working on a model | Enable **Model export with all rows** and choose a project folder | A PBIP project with the tables, relationships and measures of a supported model. |
| Export the model in one file | Enable model export and choose **Save PBIT including data …** | An experimental PBIT containing the same embedded data. |
| Export an embedded import model | Enable model export and Python execution, then choose **Save PBIX with data …** | Experimental PBIX with data. Additional Python packages required. |
| Use an existing Power BI model | Choose **Create thin PBIX with live reference …** | An experimental report with a live model reference and no embedded tables. |

**The PBIT and model PBIP include every saved row in unencrypted form, even rows excluded by filters.** Report passwords and permissions do not transfer. Use **Copy or template** for a blank InsightCraft template. The embedded model reads a snapshot. It omits original queries and connections. Bookmarks are stored as model annotations for reimport into InsightCraft.

Use unique names and unique lookup keys on the one side of each relationship, ignoring case. Fill all required visual fields and keep the original date granularity. Supported page filters include equality and numeric greater-than or less-than comparisons. Relationship keys remain text. Review inferred types for other columns, especially dates and identifiers.

**Open embedded data from PBIP/PBIT …** accepts model exports made with InsightCraft 1.4 or newer. Choose the `.pbip` file inside the complete project folder or select the `.pbit`. Keep embedded tables and generated M expressions intact. Use structure import for third-party projects and results-only exports. Retain the original report as a backup.

For **thin PBIX**, provide a trusted PBIX of your own with exactly one supported `pbiServiceLive` connection. Its target model must already contain the matching tables, fields and named measures. Use column aggregates or references such as `[Profit]`. Replace inline formulas and row counts with matching named measures in both models. Opening the file in Power BI may contact Microsoft. These exports have yet to be verified in Power BI Desktop or against a production service.

### Use a live dashboard as a report page

1. Open **Data & export → DirectQuery** and connect a database. A sample query is `SELECT Region, City, Revenue FROM Sales`.
2. In **Live-Dashboard**, group by `Region` and `City` and sum `Revenue`. A click filters both charts and the total in the database. You can set the open DirectQuery view to refresh every 15 seconds, one minute or five minutes.
3. Choose **Pin as report page**. Leave **Snapshot only** unchecked to keep querying the database during the session. In the original charts on the new page, click a region and then a city. All three results update together after each click. Queries run in sequence and may observe different database states.
4. Above the page, remove individual choices or use **Reset** or **Run again**. Reset retains the filters in effect at the time of pinning. Regular page filters work locally. **Disconnect** ends the connection for every table in that dashboard, including linked copies, and keeps the current results.

Choose **Snapshot only** for a local page from the start. In either case, the report file stores only the latest results of these queries. After reopening, you can restore a previously connected live page with a matching connection profile.

### Calculate a measure across groups

Under **Model measures → Virtual tables**, group by `Region`, choose `Revenue` as the value and set Top N to **1**. **Top N sum** inserts a formula in the editor. On an unfiltered card with the original three CSV rows, this equivalent expression returns **170** for North.

```text
VAR g = SUMMARIZE('sales', [Region], "Total", SUM([Revenue]))
RETURN SUMX(TOPN(1, g, [Total], DESC), [Total])
```

`TOPN` includes all ties at the cutoff and supports up to eight sort keys. Use `CALCULATETABLE`, `ADDCOLUMNS`, `SELECTCOLUMNS` and `FILTER` to work with intermediate tables. `SUMMARIZECOLUMNS` groups combinations present in the source rows. Virtual tables live only during evaluation and allow up to 250,000 rows and 32 computed columns. The final measure returns a number or a blank.

`LOOKUPVALUE` matches exact text keys even without a relationship. Use `ISINSCOPE` and `ISFILTERED` for context-aware calculations. Statistics include `MEDIANX`, `PERCENTILEX.INC` and `STDEVX.S`.

### Handle conversion errors

Open **Query steps → M editor → Data quality and conversion templates** to create an editable draft. On the sample CSV this expression adds a numeric column, leaving invalid values blank.

```text
Table.AddColumn(CurrentTable, "Checked",
    each try Number.FromText([Revenue], "en-US") otherwise null, type number)
```

`try … otherwise` applies to supported scalar conversions. Available cultures include `de-DE`, `en-US` and `en-GB`. Follow `Table.TransformColumnTypes` immediately with `Table.RemoveRowsWithErrors` or `Table.ReplaceErrorValues` to handle failed conversions. Filters accept parentheses, `and`, `or`, `not` and `List.Contains`. Other additions include `Date.AddMonths`, `Date.EndOfQuarter`, `Text.Proper` and grouped `List.Median`.

Several steps can reuse an earlier table. Define steps in order and use every step in the final result. Scripts allow up to 256 KiB and 256 generated steps. Simultaneous intermediate tables share a limit of eight million cells and 256 MiB of text.

## Reports, queries and dashboards

- Save up to 64 named filter selections per page under **Filters → Bookmarks**. Ctrl+click another page tab to add the current filters there. Undo reverses the change. Templates omit bookmarks.
- Use qualified fields and measures, RELATED, RELATEDTABLE, VALUES, RANKX and additional date windows. Relationships need an unambiguous direction and unique lookup keys. RANKX works with a single column under ALL, ALLSELECTED or VALUES.
- The M editor can build dependent tables with joins, append, pivot and unpivot. Join keys match exact text. Refresh the inputs together. A failure leaves previous values intact.
- With model export off, **File → Power BI · Import/Export** creates a PBIP project with one embedded table per visual. Refresh in Power BI Desktop to load the results. This unencrypted export carries calculated values, titles and layout. Original formulas, connections, relationships, roles, bookmarks and interactions are omitted. Specialized visuals use tables.
- Use `--refresh-report INPUT.icraft SOURCES.json NEW.icraft` with a separate trusted manifest for unattended refresh. See the [batch commands](setup/README.md) for examples.

## Report tools

**File** opens a compact menu without obscuring the report. Press **Alt+F** to open and **Esc** to close.

- **Build → Model measures** stores reusable calculations in the current table. Use `SUM([Revenue])-SUM([Costs])` as `Profit`, then `DIVIDE([Profit], SUM([Revenue]), 0) * 100` as a second measure. The DAX subset includes variables, iterators, CALCULATE, selected filters and date windows. Date windows work on continuous ranges.
- **Query steps → M editor** reads supported transformations such as `let S = CurrentTable, T = Table.FirstN(S, 20) in T`. Preview before applying the steps. Filtering, grouping, types, sorting, splitting, merging and filling columns are supported. Scripts cannot launch external queries.
- **DirectQuery** runs grouping and drill filters in SQLite or a compatible ODBC database. Enter a SELECT suitable as a subquery and choose a field and aggregation. Click a group to drill down. The explorer supports up to 5,000 groups. **Pin result to report** in **Explore** mode adds a single grouped table and chart. You can refresh this table during the session. Clicks in this chart filter locally.
- **File → Power BI · Import/Export** reads supported layout and model metadata from PBIX, PBIT, PBIP and PBIR sources. To import visible stored rows from trusted, unprotected PBIX import models, install Python 3.12 and PBIXRay 0.15.6 in a separate environment using [the optional adapter](bridge/README.md). Select that environment’s python.exe when prompted. Regular PBIX data import and `--import-pbix` also read supported visible measures and active one-to-many relationships with a single filter direction between visible fields. **Tables only, without layout** and the standalone Python converter omit relationships and measures from the PBIX model. Hidden fields and unsupported model items may be absent. Labels and access policies do not transfer. Check the imported fields, totals and permissions. This is a partial migration path. InsightCraft implements subsets of DAX and Power Query M. It covers only part of Power BI Service functionality.
- **File → Save as HTML** creates a self-contained, unencrypted HTML snapshot with search, sorting, page navigation and up to two selectors with at most 512 combinations including All. All selector variants remain readable. Choose an exact audience field restriction before export for separate audiences.

Version 1.7.1 reads reports from previous versions and still writes format version 3. Save a separate copy because earlier versions may reject new steps and formulas.

## Storage and sharing

Reports default to `%LOCALAPPDATA%\InsightCraft\Berichte`. By default the app keeps source paths, database credentials and SQL queries only in the current session. You can explicitly save them in a separate connection profile. Optional periodic refresh can contact connected databases during that session.

**An unprotected report contains all saved rows in plain text, including rows hidden by page filters.** Use **Protect report** to save an encrypted copy. Windows protects automatic recovery data for your user account. Keep the report password somewhere safe.

For sharing, inspect the export or use **Copy or template**. InsightCraft templates omit data rows and page filters but retain labels, formulas and literal values in query steps. A results copy can include individual data points and categories beyond the visible area.

## Build and test

Install Rust with the x64 MSVC toolchain, Visual Studio C++ Build Tools and the Windows SDK. Run these commands from the repository root.

```powershell
cargo build --locked
cargo test --locked
cargo run --locked
```

For a release build and installer, also install Python 3.11 or later and Inno Setup 7 with German language support.

```powershell
python -B setup/build_release.py
python -B setup/test_package.py -v
python -B setup/test_workflows.py -v
python -B setup/package.py
python -B setup/release.py
```

The packaging script writes `setup/dist/InsightCraft-Setup-x64.exe`. Further documentation in German covers [installation and packaging](setup/README.md), [testing](TESTBERICHT.md) and [data handling](DATENSCHUTZ.md).

Run `cargo test --locked import_workflow_tests` for local import and export checks. Temporary fixtures include UTF-16 tables and Windows-1252 text. The tests change an input file, reload it and verify values across formats. Additional cases cover duplicate JSON keys, long IDs, Excel times and network path rejection.

## License and credits

InsightCraft is available under the [MIT license](LICENSE). See [third-party notices](THIRD_PARTY.txt) for dependencies and tools. The offline map uses public-domain land outlines from [Natural Earth](https://www.naturalearthdata.com/downloads/110m-physical-vectors/110m-land/).
