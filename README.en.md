# InsightCraft

**Local data analysis and interactive reports for Windows** · Version 1.7.1 · [MIT license](LICENSE)

[Deutsch](README.md) · English · [Screenshots](docs/SCREENSHOTS.en.md) · [User guide](MANUAL.en.md) · [Release 1.7.1](docs/RELEASE.en.md)

How much profit did the business make in six months? Which region contributed the most revenue? Use InsightCraft to join tables, define measures and explore the answers in an interactive report. You can work with local files offline without an account.

[![Sales dashboard in dark mode with three totals, a monthly comparison and revenue by region](docs/dashboard-en.png)](docs/dashboard-en.png)

**Try the report** · Download [sales-en.icraft](docs/examples/sales-en.icraft) and choose **File → Open report**. Click the **North** slice of the ring chart to filter the totals. Click it again to clear the selection. Across all four regions, €118,600 in revenue minus €81,289 in costs leaves **€37,311 in profit**.

## Start on Windows

Choose a Windows package under **Releases → v1.7.1**. You need an x64 system and an OpenGL-capable graphics driver.

| Option | File and first step |
| --- | --- |
| Install | Run `InsightCraft-1.7.1-Setup-x64.exe`. Installing for your own account requires no administrator privileges. Keep the existing installation scope when upgrading. |
| Run without installing | Extract the entire `InsightCraft-1.7.1-Windows-x64.zip` archive and run `InsightCraft.exe`. Launch with `--portable` to store your profile in the writable application folder. |

To switch languages, open the settings gear, select **English** and save. The installer is unsigned, so Windows may display an unknown publisher warning. [Testing](TESTBERICHT.md) covered Windows 11 with a standard account. Windows 10 has yet to be tested separately.

## From rows to reports

| [Prepare data](docs/query-en.png) | [Connect tables](docs/model-en.png) |
| --- | --- |
| [![Four query steps clean the rows and calculate profit](docs/query-en.png)](docs/query-en.png) | [![Markets filters Sales through the shared ID column](docs/model-en.png)](docs/model-en.png) |
| **[Compare targets](docs/analysis-en.png)** | **[Present in Viewer](docs/viewer-en.png)** |
| [![A gauge tracks the revenue target and a waterfall shows profit against plan](docs/analysis-en.png)](docs/analysis-en.png) | [![Sales and profit in the read-only viewer without editing panels](docs/viewer-en.png)](docs/viewer-en.png) |

[All ten views and sample files](docs/SCREENSHOTS.en.md) · [Light theme](docs/dashboard-light-en.png) · [File menu](docs/file-menu-en.png) · [Print studio](docs/print-en.png)

## Learn more

- **[User guide](MANUAL.en.md)** · Import a CSV, calculate a column and refresh the source. Press **Ctrl+K** to find commands or **F1** for offline help.
- **[Example reports](docs/SCREENSHOTS.en.md)** · Follow the English examples for sales, query steps and target tracking.
- **[Local tools](LOKAL17.md)** · Back up reports, schedule refreshes and export pages to PDF, SVG, PNG or PowerPoint. The detailed guides for [import](DATEN17.md), [modeling](MODELL17.md) and [report design](DESIGN17.md) are in German.

**Before sharing** · Unprotected reports include filtered-out rows. The Viewer provides a read-only interface and does not restrict access to the underlying data. See the [privacy notes](DATENSCHUTZ.md).

**Power BI compatibility** · InsightCraft saves reports in its own `.icraft` format. PBIX, PBIP and PBIT exchange and support for DAX and M are partial. Some PBIX operations require an [optional local adapter](bridge/README.md).

## Development

[Windows build and tests](setup/README.md) · [Changelog](CHANGELOG.md) · [Test report](TESTBERICHT.md) · [Third-party notices](THIRD_PARTY.txt)
