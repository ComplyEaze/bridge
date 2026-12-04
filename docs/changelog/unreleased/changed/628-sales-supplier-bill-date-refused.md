- `build_import_xml` now refuses a Sales invoice whose `invoice` names a `supplier_bill_date` as
  `invoice_supplier_bill_date_not_for_sales`, instead of as input that does not match the schema
  (`voucher_schema_invalid`). A Credit Note and a Debit Note that name one get the same refusal,
  under the same code. The field is a Purchase's, which is not yet offered; nothing else a caller
  can send changes (#628).
