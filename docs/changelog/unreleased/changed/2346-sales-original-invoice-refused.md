- `build_import_xml` now refuses a Sales voucher whose `invoice` names an `original_invoice` as
  `invoice_original_not_for_sales`, instead of as input that does not match the schema
  (`voucher_schema_invalid`). The field is for a Credit Note or Debit Note, which is not built
  yet; nothing else a caller can send changes (#2346).
