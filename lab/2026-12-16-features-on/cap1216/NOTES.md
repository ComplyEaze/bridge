# cap1216 screen notes and defaults seen (UTC times, 2026-12-16)

TallyPrime 7.2 Silver. Shot names are in `shots/`.

## Before Part 1

- **12:59Z:** the sheet (`sheet.md`, 61953 bytes) and `cap1216.py` matched their sha256. `make` gave `MAKE OK`. Port 9001 had Tally's Listen rows only.
- **1.0, 14:04Z:** Tally was at Select Company with no company loaded. No book named `BRIDGE FEATURES LAB` existed.

## Part 1

### 1.1 Company, 14:04Z to 14:05Z

- Opened Create Company from the Select Company list. Alt+K did nothing while that list was open.
- The screen's fields:
  - Company Data Path (Tally's default, not typed);
  - Company Name and Mailing Name;
  - Address, State, Country, Pincode, Telephone, Mobile (shown as `+91 -`), Fax, E-mail and Website;
  - Base Currency symbol and Formal name;
  - Financial year beginning from, and Books beginning from.
- The screen had no Maintain choice, no statutory compliance field and no security field.
- Keyed:
  - Name `BRIDGE FEATURES LAB`. Tally filled the mailing name the same.
  - State kept at its default, Not Applicable. Country India. Every contact field blank. Currency kept at its default (rupee symbol, INR).
  - Financial year: the default 1-Apr-26 was replaced by 1-Apr-25. Books beginning then showed 1-Apr-25, and was kept.
- Accept? Yes gave "Company created successfully.", and Company Features (F11) opened by itself (`p1-1-company-accept.jpg`).

### 1.2 Company Features (F11), 14:05Z to 14:09Z

- **Defaults shown** (Show more features Yes, Show all features Yes):
  - Maintain Accounts Yes; Bill-wise entry Yes; Cost Centres No; Interest Calculation No.
  - Maintain Inventory Yes; Integrate Accounts with Inventory Yes; multiple Price Levels No; Batches No; Job Order Processing No; Cost Tracking No; Job Costing No.
  - **GST Yes**; TDS, TCS, VAT, Excise and Service Tax No.
  - Browser Access for Reports Yes; Tally.NET Services No.
  - Maintain Payroll No; Payroll Statutory No (greyed).
  - Payment Request, multiple addresses and Mark modified vouchers No.
  - Shot: `p1-2-f11-stop.jpg`.
- **Not on F11:** any budget switch or BoM switch. The run paused there by the sheet's rule, and went on by the recorded word.
- **14:06Z to 14:07Z keyed:**
  - multiple Price Levels No to Yes. No sub-screen opened.
  - GST Yes to No.
  - Maintain Payroll No to Yes. Payroll Statutory became active and was left No.
  - Cost Centres stayed No; it did not turn on with payroll.
  - Shot `p1-2-f11-after-before-accept.jpg`. Accept Yes led to the Gateway.
- **14:08Z:** F11 re-opened showed the saved values (`p1-2-f11-saved-reopened.jpg`). F11 offered no place to name a price level, so the run paused by the sheet's rule.
- **14:09Z:** on the recorded word, opened F11 > I: More Details. Its List of Company Details shows:
  - PAN/CIN Details;
  - MSME Registration Details;
  - Credit Days Allowed for Micro & Small Parties, default 45;
  - Price Levels.
  - Shot: `p1-2-more-details-list.jpg`.
- **Price Levels:** keyed `BFL WHOLESALE` on row 1 (`p1-2-price-levels-keyed.jpg`). Ctrl+A saved it with no Accept? box. Re-opened, it shows `BFL WHOLESALE` (`p1-2-more-details-saved.jpg`).

### 1.3 Unit, 14:10Z to 14:11Z

- The Create list shows these masters, plus Statutory Details (`p1-3-create-menu.jpg`):
  - Accounting: Group, Ledger, Currency, Voucher Type.
  - Inventory: Stock Group, Stock Category, Stock Item, Unit, Godown, Price levels, Price List (Stock Group), Price List (Stock Category).
  - Payroll: Employee Group, Employee, Units (Work), Attendance/Production Type, Pay Heads, Payroll Voucher Type.
- Unit: Type Simple (default), Symbol `Nos`, Formal name Numbers, decimal places 0 (default). No UQC field is shown (`p1-3-unit-saved.jpg`).

### 1.4 Stock items and BoM, 14:11Z to 14:15Z

- The item fields: Name, alias, Under (default Primary), Units (default Not Applicable), Rate of Duty (left blank; shows 0) and the Opening Balance columns.
- Keyed `BFL COMPONENT` and `BFL FINISHED`, both Under Primary with Units Nos and no opening quantity.
- **Where the BoM is:** not on the item screen, not on F12 and not on F11. It is under Item > I: More Details: the list's Show More reveals Components list (BoM) (`p1-4-item-more-details.jpg`).
- **BoM keyed:** BOM name `BFL BOM ONE`; Unit of manufacture 1 Nos; item `BFL COMPONENT`, quantity 2 Nos. There is no godown column and no type-of-item column (`p1-4-bom-subscreen.jpg`). Saved 14:14Z.
- **Alter checks, 14:15Z:**
  - `p1-4-component-alter.jpg` and `p1-4-finished-alter.jpg`.
  - The More Details of `BFL FINISHED` show Components list (BoM): BFL BOM ONE (`p1-4-finished-bom-in-more-details.jpg`).

### 1.5 Price list, 14:15Z to 14:16Z

- Opened Create > Price List (Stock Group).
- Header:
  - Stock Group: the list offered only All Items.
  - Price Level: `BFL WHOLESALE`.
  - Applicable From: 1-Apr-25 (default).
- The grid's columns: S.No., Particulars, Quantities From and Less than, Rate, Disc. %, Historical Details, Cost Price.
- Row 1: `BFL FINISHED`, rate 100 (shown 100.00/Nos), discount 0. Saved and re-opened (`p1-5-price-list-saved.jpg`).

### 1.6 Employee group and employee, 14:16Z to 14:17Z

- Employee Group: Name, alias, Under (default Primary), Define salary details (default No). No category field. Keyed `BFL STAFF`, Primary.
- Employee: `BFL EMPLOYEE ONE`, Under `BFL STAFF`, Date of joining 1-Apr-2025 (default). Every other field was left blank.
- The Alter view at 14:21Z shows a Date of resignation/retirement field, blank. Phone no. shows `+91 -`, which is Tally's prefix (`p1-6-employee-alter.jpg`).

### 1.7 Pay head, 14:17Z to 14:20Z

- **Defaults on open:** Earnings for Employees; Income type Fixed; Under Direct Expenses; Affect net salary Yes; gratuity No; Calculation type As User Defined Value (`p1-7-payhead-defaults.jpg`).
- **Keyed:** `BFL BASIC PAY`; Under Indirect Expenses. Tally filled the payslip name `BFL BASIC PAY`.
- **Calculation type:** the list holds As Computed Value, As User Defined Value (the default), Flat Rate, On Attendance and On Production (`p1-7-calc-type-default.jpg`). Chose Flat Rate.
- **Calculation period:** Flat Rate opened this field, which the sheet does not name. The list holds Days (the default), Fortnights, Months and Weeks. The run paused there (`p1-7-flat-rate-period-stop.jpg`), and went on by the recorded word with Days.
- **Rounding Method:** the list holds Not Applicable (the default), Downward Rounding, Normal Rounding and Upward Rounding. Kept Not Applicable (`p1-7-period-days-rounding-list.jpg`).
- Saved 14:20Z. Re-opened in Alter, it matches what was keyed (`p1-7-payhead-alter.jpg`).

### 1.8 Ledger, 14:21Z to 14:22Z

- The screen's fields (`p1-8-ledger-creation-blank.jpg`):
  - Under, shown as Indirect Expenses;
  - Type of Ledger (Not Applicable or Invoice Rounding);
  - Mailing Details, Banking Details and PAN/IT No.;
  - Opening Balance.
- No cost-centre question is shown.
- Keyed `BFL OFFICE EXPENSE`, Under Indirect Expenses, Type Not Applicable.
- In Alter, Tally had filled the mailing name `BFL OFFICE EXPENSE` (`p1-8-ledger-alter.jpg`).
- The ledger list holds `BFL BASIC PAY`, `BFL OFFICE EXPENSE`, Cash, and Profit & Loss A/c (`p1-8-ledger-list.jpg`).

### 1.9 Budget, 14:22Z to 14:24Z

- The Create list does not show Budget (`p1-9-create-menu-top.jpg`, `p1-9-create-menu-end.jpg`). The list's own Show More adds Budget, Scenario and Credit Limits under Accounting Masters, and Employee Category under Payroll (`p1-9-create-menu-show-more.jpg`).
- **Keyed:** `BFL BUDGET ONE`; Under Primary; period 1-Apr-25 to 31-Mar-26; Groups No (default); Ledgers Yes.
- **Ledger Budgets sub-screen:** columns Account Name, Type of Budget, Amount.
  - Row 1: `BFL OFFICE EXPENSE`.
  - Type of Budget: On Nett Transactions. The default was On Closing Balance.
  - Amount 1000, shown 1,000.00. There is no Dr/Cr marker or prompt, and no cost-centre column.
  - Shot: `p1-9-budget-ledger-subscreen-created.jpg`.
- Saved 14:24Z.
- **In Alter:** the Set/Alter switches show No on re-open (`p1-9-budget-alter.jpg`). Setting Ledgers to Yes only to view shows the row as saved (`p1-9-budget-ledger-subscreen-alter.jpg`). Left by Quit with nothing saved.

### 1.10 Gateway, 14:25Z

- `BRIDGE FEATURES LAB` alone; period 1-Apr-25 to 31-Mar-26; No Vouchers Entered (`p1-10-gateway.jpg`).

## Part 2, 14:27Z to 14:31Z

- See `log.txt` and `RESULTS.md`. Tally stayed on the Gateway throughout (`p2-after-mz-gateway.jpg`).
- One capture taken after S4 came back all dark. The full screenshot four seconds later showed the Gateway unchanged. Recorded as a capture glitch.
- `kimi-webbridge.exe` 6264 (started 2026-12-15 21:18 local) was running throughout. The narrower process filter used at 12:59Z did not list it. It was left untouched, as was `bridge.exe` 16736.

## Part 3, 14:31Z to 14:33Z

- **Alt+F3 (14:31:40Z):** it opened Select Company with every company in the data folder listed, not a Shut box. The run paused there with nothing chosen (shot kept on the lab PC).
- **Esc, once:** it closed the list with nothing chosen. The Gateway came back with `BRIDGE FEATURES LAB` alone (`p3-gateway-after-esc.jpg`).
- **The K: Company menu** (`p3-company-menu.jpg`):
  - Create, Alter, ChanGe (F3), Select (Alt+F3), SHut (Ctrl+F3);
  - Online Access: Connect, Disconnect, Connectivity Status, Remote Access, Browser Access;
  - Configure: Features (F11), Security, TallyVault, Online Access.
- **SHut:** it opened Shut Company, listing only `BRIDGE FEATURES LAB`. Enter shut it, with no other prompt (no delete, backup or password). Tally went to Select Company with no company loaded (shot kept on the lab PC).
- **14:32:51Z:** port 9001 had Tally's two Listen rows and TIME_WAIT rows only.
- **The book was not deleted.**
