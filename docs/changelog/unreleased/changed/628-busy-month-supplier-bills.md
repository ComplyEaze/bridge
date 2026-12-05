- A GST Purchase on a busy book is no longer refused only because a month of its supplier bill's
  financial year is predicted, from its number read, to hold too many vouchers to read whole (a
  month predicted within the budget whose whole read still proves too large or too slow is refused
  as before). Such a month is now read for the vouchers
  touching the supplier's ledger alone, with the request the `outstandings` party detail already
  sends, and the build, the post and the approval window say so: the result lists each such month
  in `supplier_bill_ledger_only_months` with a warning, and the window's checked line counts them
  as "ledger only". In those months a copy of the bill under another ledger that carries only the
  supplier's GSTIN is not found, nor one whose bill number is written another way and that only
  the bill date would show; a copy that is found is refused as possibly booked, since that read
  carries no bill date; and whether the read returned every voucher of the ledger is not checked.
  A month is still refused as `purchase_supplier_bills_not_checked` when that narrower read is too
  large or too slow as well, or when the supplier's ledger name holds anything other than ASCII
  letters, digits and single spaces (the detail names the code). The narrower check has not been
  measured on a real Tally (#628).
