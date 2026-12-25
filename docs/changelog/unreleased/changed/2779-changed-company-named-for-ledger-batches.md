- `post_ledger_creates` and `post_stock_item` now say which company details no longer match the
  saved batch, in `company_differs`: `name`, `guid`, `company_number` or `books_from`. When no send
  is recorded, the refusal also gives the cause `master_company_changed` and a next step. A batch
  that was sent keeps the next step it had. An answer limited to fewer than 4,096 bytes leaves
  these out (#2779).
