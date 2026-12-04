- `build_import_xml` now refuses a voucher of type `Purchase` as `import_voucher_type_unqualified`,
  before anything is read from Tally, instead of as input that does not match the schema
  (`voucher_schema_invalid`). `voucher_schema` does not offer the type: a GST Purchase is built
  only in tests until one has been posted and read back on a real Tally (#628).
