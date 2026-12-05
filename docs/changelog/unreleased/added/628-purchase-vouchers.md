- With posting on, `build_import_xml` and `post_import` now take one GST Purchase, alone in its
  batch: `reference` is the supplier's bill number and `invoice.supplier_bill_date` its date, on
  or before the Purchase and in its financial year. It is built only into a Purchase type
  numbered Manual with duplicates prevented, from a supplier registered Regular in the company's
  own state (CGST and State Tax, no IGST) whose ledger is not bill-wise. A bill already booked
  for that supplier in its financial year is refused. So is a Purchase whose year cannot be read
  whole: a month too busy to read in one request, or one Tally does not answer in time. No
  Purchase has yet been posted end to end on a lab book. **Downgrade:** once a Purchase is
  saved, do not install 0.8.0 or an older release on this computer: it can refuse this
  computer's import journal, and then every import and verification stops there. To recover,
  install this release or a later one again. Do not edit the journal by hand (#628).
