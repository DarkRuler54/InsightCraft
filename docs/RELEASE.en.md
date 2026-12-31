# InsightCraft 1.7.1

Build interactive reports from local files on Windows, filter results and export pages as PDFs, images or presentations. InsightCraft works offline with local data, requires no account and includes English and German interfaces.

![Sales report with revenue, costs and profit](dashboard-en.png)

## What changed in 1.7.1

- Page filters survive axis changes. Duplicated cards retain their click-filter exceptions.
- Sorting and filtering keep adjacent large integer keys distinct.
- `DISTINCTCOUNT` counts a blank once when present. Review measures that use columns with blanks.
- CSV import handles spaces before quoted multiline fields. Invalid Excel sheet references and missing cached ODS results are reported.
- An export error no longer disables scheduled refresh.

![Targets and trends with a waterfall chart and stacked columns](analysis-en.png)

## Choose a download

- **Windows x64** · Run `InsightCraft-1.7.1-Setup-x64.exe` to install or extract `InsightCraft-1.7.1-Windows-x64.zip` to run without installation.
- **Try the examples** · `InsightCraft-1.7.1-Screenshots.zip` includes 20 screenshots and six editable sample reports. Open `examples/sales-en.icraft` with **Ctrl+O**. For eight more examples, download `InsightCraft-1.7.1-Praxis.zip`.
- **Source code** · `InsightCraft-1.7.1-Source.zip` includes the project, manuals and build instructions. Check file hashes against `SHA256SUMS.txt`.

The installer is unsigned. Windows 11 testing included installation, upgrade from 1.7.0 and removal without administrator privileges. Windows 10 was not tested separately. Support for Power BI formats, DAX and M is partial.

[Browse all screenshots](SCREENSHOTS.en.md)
