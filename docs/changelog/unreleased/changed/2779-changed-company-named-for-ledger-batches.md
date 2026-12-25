- `post_ledger_creates` and `post_stock_item` now say which company details no longer match the
  saved batch, in `company_differs`: `name`, `company_number` or `books_from`. A refusal before
  anything is sent also gives the cause `master_company_changed` and a next step. A batch with a
  send on record keeps the next step it had. An answer limited to fewer than 4,096 bytes leaves
  the new details out (#2779).
