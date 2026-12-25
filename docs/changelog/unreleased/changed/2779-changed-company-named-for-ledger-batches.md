- `post_ledger_creates` and `post_stock_item` now say which company details no longer match the
  saved batch, in `company_differs`: `name`, `company_number` or `books_from`. Where Bridge
  has no send on record, a refusal also gives the cause `master_company_changed` and a next step.
  Where a send is on record, or the record cannot be read, the next step is the one given before.
  An answer limited to fewer than 4,096 bytes leaves the new details out (#2779).
