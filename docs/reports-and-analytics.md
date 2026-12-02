# F DORA Reports & Analytics

## Overview

The Reports workspace reads financial data from PostgreSQL. It supports a custom date range and shortcuts for today, the current week, and the current month.

All reporting periods use the Asia/Colombo business timezone. Date filters are inclusive.

## API

`GET /api/v1/reports?from=YYYY-MM-DD&to=YYYY-MM-DD`

Requires an authenticated Owner or Cashier session. Both date parameters are required by the desktop UI. Invalid dates and a start date later than the end date return HTTP 400.

The response contains:

- `summary`: paid sales, paid bill count, average bill, active recorded expenses, and sales less expenses.
- `daily`: paid sales and bill count grouped by Colombo business date.
- `payment_breakdown`: paid amounts and transaction counts grouped by payment method.
- `service_breakdown`: dine-in and takeaway paid sales.
- `expense_breakdown`: active expenses grouped by category.
- `cash_sessions`: opening cash, cash sales, cash expenses, expected and actual closing balances, and variance.

Cancelled bills and cancelled expenses are excluded. Only paid payments against issued bills contribute to sales. Date filtering is performed in PostgreSQL using `AT TIME ZONE 'Asia/Colombo'`.

## Financial interpretation

`Sales less expenses` is an operating estimate, not net profit. F DORA currently does not track ingredient costs, cost of goods sold, payroll, tax liabilities, or every possible operating cost. Do not present this value as accounting profit.

Cash closing expected balance is opening cash plus cash sales minus active cash expenses linked to that register session. Non-cash payments and expenses do not affect the physical drawer.

## Exports

- **CSV:** the exported UTF-8 CSV includes summary figures, daily sales, payment and service breakdowns, expenses, cash-session history, and the financial interpretation note. It can be opened in Excel.
- **PDF:** use Print / Save PDF and choose the browser or Windows print dialog's Save as PDF option.

The CSV export is Excel-compatible. A native `.xlsx` workbook export is also available from the reports screen, with separate Summary, Daily Sales, Payments, Service, Expenses and Cash Closing sheets.