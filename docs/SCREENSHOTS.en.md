# InsightCraft 1.7.1 in ten views

[Deutsch](SCREENSHOTS.md) · English

These screenshots show InsightCraft for Windows with fictional sales data. Click any image for the full 1440 × 900 view. Download a sample and open the `.icraft` file with **Ctrl+O**. To switch the interface to English, open the settings gear, select **English** and save.

[Sales report](examples/sales-en.icraft) · [Query steps](examples/query-en.icraft) · [Targets and trends](examples/analysis-en.icraft)

## 1 · Explore six months of sales

The [sales report](examples/sales-en.icraft) compares the months on the left and the four regions on the right. North accounts for the largest share of revenue at 31.3%. Select the blue slice to focus on that region.

[![Revenue, costs and profit above a monthly comparison and revenue by region](dashboard-light-en.png)](dashboard-light-en.png)

## 2 · Check individual records

The **Sales** table contains four entries per month. The first January row shows €4,620 in revenue and €3,303 in costs. The panel on the right lists actions for the selected column.

[![Data view with 24 sales records and the Month column selected](data-en.png)](data-en.png)

## 3 · Follow the query steps

The [query example](examples/query-en.icraft) trims whitespace, removes duplicates, calculates `[Revenue] - [Costs]` and sorts by profit. The first row shows a profit of €2,754 in June for ID 1.

[![Four applied steps and a preview sorted by profit in descending order](query-en.png)](query-en.png)

## 4 · Connect regions to sales

Open **Model view** in the sales report. The arrow at the bottom shows how a filter on **Markets** reaches **Sales** through the shared **ID** column.

[![Model view showing the relationship from Markets to Sales via ID](model-en.png)](model-en.png)

## 5 · Compare results with targets

In [Targets and trends](examples/analysis-en.icraft), revenue falls €1,400 short of the €120,000 target. Profit exceeds the six-month plan by €1,311. The waterfall chart shows how each month contributed.

[![Revenue gauge, June trend, profit, monthly waterfall and stacked columns](analysis-en.png)](analysis-en.png)

## 6 · Present the report

Choose **File → Open in Viewer** to hide the editing panels. Switch pages at the top or press **F11** for full screen. Choose **Reset** to clear a temporary selection.

[![Viewer with page selection, Reset, PDF and full screen controls](viewer-en.png)](viewer-en.png)

## 7 · Prepare a document

Use **Print studio** to include all report pages in a PDF. Preview the current page before saving. You can also append result tables or add a header and footer.

[![Print studio with PDF selected and All pages enabled](print-en.png)](print-en.png)

## 8 · Schedule a refresh

Open **Local tools → Jobs** and choose a refresh interval for a saved report. The example shows five minutes. Choose **Remember and enable refresh** to turn it on.

[![Local jobs with a refresh interval and a button to save a job template](jobs-en.png)](jobs-en.png)

## 9 · Work in dark mode

The **Data & export** ribbon groups source, refresh and export commands. The application switches to a dark theme while the report page keeps its white background.

[![Sales report in dark mode with the Data and export ribbon open](dashboard-en.png)](dashboard-en.png)

## 10 · Open and share files

The **File** menu opens at the top left and keeps the workspace visible. It includes **Protect report**, **Copy or template** and the export commands.

[![Open File menu with the report workspace visible behind it](file-menu-en.png)](file-menu-en.png)
