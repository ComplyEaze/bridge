- `build_import_xml` now refuses a voucher of type `Credit Note` or `Debit Note` as a type it
  does not build yet (`import_voucher_type_unqualified`, whose next step says to enter it in
  Tally and not to rebuild it as a Journal), instead of as input that does not match the schema
  (`voucher_schema_invalid`). Neither type is offered, built or posted yet (#2346).
